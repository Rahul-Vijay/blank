-- Who may use what in the org schema: row security and its policies, rights that were
-- granted or taken away, and settings the org role keeps for itself.

-- Rights as plain text, the same whatever order they were granted in. NULL when there are none.
CREATE FUNCTION blank.acl_text(acl aclitem[]) RETURNS text
LANGUAGE sql STABLE
SET search_path = pg_catalog
AS $$
    SELECT string_agg(g.grantee || ': ' || g.rights, ', ' ORDER BY g.grantee)
      FROM (SELECT CASE WHEN x.grantee = 0 THEN 'everyone' ELSE x.grantee::regrole::text END AS grantee,
                   string_agg(lower(x.privilege_type) || CASE WHEN x.is_grantable THEN ' (may pass on)' ELSE '' END,
                              ' ' ORDER BY x.privilege_type) AS rights
              FROM aclexplode(acl) x
             GROUP BY 1) g
$$;

REVOKE ALL ON FUNCTION blank.acl_text(aclitem[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.acl_text(aclitem[]) TO org;

CREATE FUNCTION blank.org_schema_rights() RETURNS TABLE (kind text, name text, definition text)
LANGUAGE sql STABLE
SET search_path = pg_catalog
AS $$
    SELECT 'row security', c.relname::text,
           CASE WHEN c.relrowsecurity THEN 'on' ELSE 'off' END
           || CASE WHEN c.relforcerowsecurity THEN ', also for the owner' ELSE '' END
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND (c.relrowsecurity OR c.relforcerowsecurity)
  UNION ALL
    SELECT 'policy', p.tablename || '.' || p.policyname,
           lower(p.permissive) || ' for ' || lower(p.cmd) || ' to '
           || (SELECT string_agg(r::text, ', ' ORDER BY r::text) FROM unnest(p.roles) r)
           || coalesce(' using (' || p.qual || ')', '')
           || coalesce(' with check (' || p.with_check || ')', '')
      FROM pg_policies p
     WHERE p.schemaname = 'org'
  UNION ALL
    -- Rights on tables, views and sequences, when they are not what a new one starts with.
    SELECT 'rights', c.relname::text, coalesce(blank.acl_text(c.relacl), 'none')
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relkind IN ('r', 'p', 'v', 'm', 'S', 'f')
       AND c.relacl IS NOT NULL
       AND blank.acl_text(c.relacl) IS DISTINCT FROM
           blank.acl_text(acldefault(CASE c.relkind WHEN 'S' THEN 's' ELSE 'r' END::"char", c.relowner))
  UNION ALL
    SELECT 'rights', c.relname || '.' || a.attname, blank.acl_text(a.attacl)
      FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid
     WHERE c.relnamespace = 'org'::regnamespace AND a.attnum > 0 AND NOT a.attisdropped
       AND blank.acl_text(a.attacl) IS NOT NULL
  UNION ALL
    SELECT 'rights', p.proname || '(' || pg_get_function_identity_arguments(p.oid) || ')',
           coalesce(blank.acl_text(p.proacl), 'none')
      FROM pg_proc p
     WHERE p.pronamespace = 'org'::regnamespace AND p.proacl IS NOT NULL
       AND blank.acl_text(p.proacl) IS DISTINCT FROM blank.acl_text(acldefault('f', p.proowner))
  UNION ALL
    SELECT 'rights on a type', t.typname::text, coalesce(blank.acl_text(t.typacl), 'none')
      FROM pg_type t
     WHERE t.typnamespace = 'org'::regnamespace AND t.typacl IS NOT NULL
       AND blank.acl_text(t.typacl) IS DISTINCT FROM blank.acl_text(acldefault('T', t.typowner))
  UNION ALL
    SELECT 'rights on the schema', n.nspname::text, coalesce(blank.acl_text(n.nspacl), 'none')
      FROM pg_namespace n
     WHERE n.nspname = 'org' AND n.nspacl IS NOT NULL
       AND blank.acl_text(n.nspacl) IS DISTINCT FROM blank.acl_text(acldefault('n', n.nspowner))
  UNION ALL
    SELECT 'rights given to new things',
           CASE d.defaclobjtype WHEN 'r' THEN 'tables' WHEN 'S' THEN 'sequences'
                                WHEN 'f' THEN 'functions' WHEN 'T' THEN 'types'
                                WHEN 'n' THEN 'schemas' ELSE d.defaclobjtype::text END
           || ' made by ' || d.defaclrole::regrole::text
           || CASE WHEN d.defaclnamespace = 0 THEN ', anywhere' ELSE '' END,
           coalesce(blank.acl_text(d.defaclacl), 'none')
      FROM pg_default_acl d
     WHERE d.defaclnamespace = 'org'::regnamespace
        OR (d.defaclnamespace = 0 AND d.defaclrole = 'org'::regrole)
  UNION ALL
    SELECT 'role settings',
           'org' || CASE WHEN s.setdatabase = 0 THEN ' everywhere' ELSE '' END,
           (SELECT string_agg(setting, ', ' ORDER BY setting) FROM unnest(s.setconfig) setting)
      FROM pg_db_role_setting s
     WHERE s.setrole = 'org'::regrole
       AND s.setdatabase IN (0, (SELECT d.oid FROM pg_database d WHERE d.datname = current_database()))
$$;

REVOKE ALL ON FUNCTION blank.org_schema_rights() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.org_schema_rights() TO org;

CREATE OR REPLACE FUNCTION blank.org_schema() RETURNS TABLE (kind text, name text, definition text)
LANGUAGE sql STABLE
SET search_path = pg_catalog
AS $$
    SELECT kind, name, definition FROM (
        SELECT * FROM blank.org_schema_base()
      UNION ALL
        SELECT * FROM blank.org_schema_kinds()
      UNION ALL
        SELECT * FROM blank.org_schema_rights()
    ) items
    ORDER BY kind, name
$$;
