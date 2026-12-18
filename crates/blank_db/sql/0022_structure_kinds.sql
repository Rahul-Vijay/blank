-- More kinds of thing in the org schema: types made of fields, range types, aggregates,
-- operators, casts, rules, statistics, collations, conversions and text search set-ups.
-- The first listing keeps its body under another name, and blank.org_schema() now joins
-- the two.
ALTER FUNCTION blank.org_schema() RENAME TO org_schema_base;

CREATE FUNCTION blank.org_schema_kinds() RETURNS TABLE (kind text, name text, definition text)
LANGUAGE sql STABLE
SET search_path = pg_catalog
AS $$
    SELECT 'type', t.typname::text,
           'composite (' || coalesce((
               SELECT string_agg(quote_ident(a.attname) || ' ' || format_type(a.atttypid, a.atttypmod)
                                 || CASE WHEN a.attcollation <> 0 AND a.attcollation <> ft.typcollation
                                         THEN ' collate ' || a.attcollation::regcollation::text ELSE '' END,
                                 ', ' ORDER BY a.attnum)
                 FROM pg_attribute a JOIN pg_type ft ON ft.oid = a.atttypid
                WHERE a.attrelid = t.typrelid AND a.attnum > 0 AND NOT a.attisdropped), '') || ')'
      FROM pg_type t JOIN pg_class c ON c.oid = t.typrelid
     WHERE t.typnamespace = 'org'::regnamespace AND t.typtype = 'c' AND c.relkind = 'c'
  UNION ALL
    SELECT 'type', t.typname::text,
           'range of ' || format_type(r.rngsubtype, NULL)
           || coalesce(' collate ' || nullif(r.rngcollation, 0)::regcollation::text, '')
           || coalesce(' canonical ' || nullif(r.rngcanonical::oid, 0)::regprocedure::text, '')
           || coalesce(' subtype_diff ' || nullif(r.rngsubdiff::oid, 0)::regprocedure::text, '')
           || coalesce(' multirange ' || (SELECT m.typname FROM pg_type m WHERE m.oid = r.rngmultitypid), '')
      FROM pg_range r JOIN pg_type t ON t.oid = r.rngtypid
     WHERE t.typnamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'aggregate', p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')',
           'returns ' || format_type(p.prorettype, NULL)
           || ' sfunc ' || a.aggtransfn::oid::regprocedure::text
           || ' stype ' || format_type(a.aggtranstype, NULL)
           || coalesce(' initcond ' || quote_literal(a.agginitval), '')
           || coalesce(' finalfunc ' || nullif(a.aggfinalfn::oid, 0)::regprocedure::text, '')
           || coalesce(' combinefunc ' || nullif(a.aggcombinefn::oid, 0)::regprocedure::text, '')
           || coalesce(' serialfunc ' || nullif(a.aggserialfn::oid, 0)::regprocedure::text, '')
           || coalesce(' deserialfunc ' || nullif(a.aggdeserialfn::oid, 0)::regprocedure::text, '')
           || coalesce(' msfunc ' || nullif(a.aggmtransfn::oid, 0)::regprocedure::text, '')
           || coalesce(' minvfunc ' || nullif(a.aggminvtransfn::oid, 0)::regprocedure::text, '')
           || coalesce(' mfinalfunc ' || nullif(a.aggmfinalfn::oid, 0)::regprocedure::text, '')
           || coalesce(' mstype ' || format_type(nullif(a.aggmtranstype, 0), NULL), '')
           || coalesce(' minitcond ' || quote_literal(a.aggminitval), '')
           || coalesce(' sortop ' || nullif(a.aggsortop, 0)::regoperator::text, '')
           || ' kind ' || a.aggkind::text || a.aggnumdirectargs
           || ' extra ' || a.aggfinalextra::text || '/' || a.aggmfinalextra::text
           || ' modify ' || a.aggfinalmodify::text || a.aggmfinalmodify::text
           || ' space ' || a.aggtransspace || '/' || a.aggmtransspace
           || ' parallel ' || p.proparallel::text
           || CASE WHEN p.proisstrict THEN ' strict' ELSE '' END
      FROM pg_aggregate a JOIN pg_proc p ON p.oid = a.aggfnoid
     WHERE p.pronamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'function', p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')',
           pg_get_functiondef(p.oid)
      FROM pg_proc p
     WHERE p.pronamespace = 'org'::regnamespace AND p.prokind = 'w'
  UNION ALL
    SELECT 'operator',
           o.oprname || '(' || coalesce(format_type(nullif(o.oprleft, 0), NULL), 'none') || ', '
           || format_type(o.oprright, NULL) || ')',
           'function ' || o.oprcode::oid::regprocedure::text
           || ' returns ' || coalesce(format_type(nullif(o.oprresult, 0), NULL), 'nothing yet')
           || coalesce(' commutator ' || nullif(o.oprcom, 0)::regoperator::text, '')
           || coalesce(' negator ' || nullif(o.oprnegate, 0)::regoperator::text, '')
           || coalesce(' restrict ' || nullif(o.oprrest::oid, 0)::regprocedure::text, '')
           || coalesce(' join ' || nullif(o.oprjoin::oid, 0)::regprocedure::text, '')
           || CASE WHEN o.oprcanmerge THEN ' merges' ELSE '' END
           || CASE WHEN o.oprcanhash THEN ' hashes' ELSE '' END
      FROM pg_operator o
     WHERE o.oprnamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'cast', format_type(k.castsource, NULL) || ' as ' || format_type(k.casttarget, NULL),
           CASE k.castmethod WHEN 'f' THEN 'function ' || k.castfunc::regprocedure::text
                             WHEN 'i' THEN 'through text' ELSE 'as it is stored' END
           || ' context ' || k.castcontext::text
      FROM pg_cast k
      JOIN pg_type s ON s.oid = k.castsource
      JOIN pg_type t ON t.oid = k.casttarget
     WHERE s.typnamespace = 'org'::regnamespace OR t.typnamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'rule', c.relname || '.' || r.rulename,
           pg_get_ruledef(r.oid, true)
           || CASE r.ev_enabled WHEN 'O' THEN '' ELSE ' (enabled: ' || r.ev_enabled::text || ')' END
      FROM pg_rewrite r JOIN pg_class c ON c.oid = r.ev_class
     WHERE c.relnamespace = 'org'::regnamespace AND r.rulename <> '_RETURN'
  UNION ALL
    SELECT 'statistics', s.stxname::text,
           pg_get_statisticsobjdef(s.oid) || coalesce(' target ' || s.stxstattarget, '')
      FROM pg_statistic_ext s
     WHERE s.stxnamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'collation', c.collname::text,
           (to_jsonb(c) - 'oid' - 'collname' - 'collnamespace' - 'collowner' - 'collversion')::text
      FROM pg_collation c
     WHERE c.collnamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'conversion', v.conname::text,
           pg_encoding_to_char(v.conforencoding) || ' to ' || pg_encoding_to_char(v.contoencoding)
           || ' with ' || v.conproc::oid::regprocedure::text
           || CASE WHEN v.condefault THEN ' (used unless another is named)' ELSE '' END
      FROM pg_conversion v
     WHERE v.connamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'text search dictionary', d.dictname::text,
           'template ' || (SELECT n.nspname || '.' || t.tmplname
                             FROM pg_ts_template t JOIN pg_namespace n ON n.oid = t.tmplnamespace
                            WHERE t.oid = d.dicttemplate)
           || coalesce(' options ' || d.dictinitoption, '')
      FROM pg_ts_dict d
     WHERE d.dictnamespace = 'org'::regnamespace
  UNION ALL
    SELECT 'text search configuration', c.cfgname::text,
           'parser ' || (SELECT n.nspname || '.' || p.prsname
                           FROM pg_ts_parser p JOIN pg_namespace n ON n.oid = p.prsnamespace
                          WHERE p.oid = c.cfgparser)
           || coalesce(' ' || (SELECT string_agg(m.maptokentype || ':' || m.mapseqno || ':'
                                                 || m.mapdict::regdictionary::text, ' '
                                                 ORDER BY m.maptokentype, m.mapseqno)
                                 FROM pg_ts_config_map m WHERE m.mapcfg = c.oid), '')
      FROM pg_ts_config c
     WHERE c.cfgnamespace = 'org'::regnamespace
$$;

REVOKE ALL ON FUNCTION blank.org_schema_kinds() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.org_schema_kinds() TO org;

-- Lists everything in the org schema, sorted.
CREATE FUNCTION blank.org_schema() RETURNS TABLE (kind text, name text, definition text)
LANGUAGE sql STABLE
SET search_path = pg_catalog
AS $$
    SELECT kind, name, definition FROM (
        SELECT * FROM blank.org_schema_base()
      UNION ALL
        SELECT * FROM blank.org_schema_kinds()
    ) items
    ORDER BY kind, name
$$;

REVOKE ALL ON FUNCTION blank.org_schema() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.org_schema() TO org;
