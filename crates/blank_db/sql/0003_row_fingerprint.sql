-- A short text that changes whenever the rows of an org table change: the row count and a sum of row hashes.
CREATE FUNCTION blank.row_fingerprint(table_name text) RETURNS text
LANGUAGE plpgsql
AS $$
DECLARE
    result text;
BEGIN
    EXECUTE format(
        'SELECT count(*)::text || '':'' || coalesce(sum(hashtextextended(t::text, 0)), 0)::text FROM org.%I t',
        table_name
    ) INTO result;
    RETURN result;
END
$$;

REVOKE ALL ON FUNCTION blank.row_fingerprint(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.row_fingerprint(text) TO org;
