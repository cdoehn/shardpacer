-- AK-110 / SP-18.02. Run on a read-only connection with :batch bound to one real batch ID.
-- Emit one JSON record. Times are observations in the controller's monotonic clock domain.
WITH selected AS (
    SELECT b.batch_id, b.received, t.exit_code,
           (SELECT r.durable FROM winners w JOIN results r USING (attempt_id)
             WHERE w.batch_id=b.batch_id ORDER BY r.rowid DESC LIMIT 1) AS durable
      FROM batches b LEFT JOIN batch_terminal t USING (batch_id) WHERE b.batch_id=:batch
), intervals AS (
    SELECT 'batch' AS kind, batch_id AS id, received AS start, durable AS stop,
           CASE WHEN exit_code IS NULL THEN 'batch_open'
                WHEN exit_code NOT IN (0,1) THEN 'nonregular_batch' END AS excluded
      FROM selected
    UNION ALL
    SELECT 'start',attempt_id,ready,grant_sent,NULL FROM attempts WHERE batch_id=:batch
), causes AS (
    SELECT *, CASE WHEN excluded IS NOT NULL THEN excluded
                   WHEN start IS NULL OR stop IS NULL THEN 'missing_endpoint'
                   WHEN json_extract(start,'$.domain')<>json_extract(stop,'$.domain') THEN 'clock_domain_changed'
                   WHEN json_extract(start,'$.nanos')>json_extract(stop,'$.nanos') THEN 'clock_reversed'
              END AS reason FROM intervals
), samples AS (
    SELECT *, CASE WHEN reason IS NULL THEN json_extract(stop,'$.nanos')-json_extract(start,'$.nanos') END AS elapsed
      FROM causes
), ranked AS (
    SELECT elapsed, row_number() OVER (ORDER BY elapsed) AS rank, count(*) OVER () AS n
      FROM samples WHERE kind='start' AND reason IS NULL
)
SELECT json_object(
    'batch_id', b.batch_id, 'batch_exit_code', b.exit_code, 'batch_ns', s.elapsed,
    'batch_reason', s.reason, 'received', json(s.start), 'last_required_commit', json(s.stop),
    'valid_starts', (SELECT count(*) FROM ranked),
    'median_start_ns', (SELECT avg(elapsed) FROM ranked WHERE rank IN ((n+1)/2,(n+2)/2)),
    'p95_start_ns', (SELECT elapsed FROM ranked WHERE rank=(95*n+99)/100),
    'p99_start_ns', (SELECT elapsed FROM ranked WHERE rank=(99*n+99)/100),
    'starts', json((SELECT json_group_array(json_object(
        'attempt_id', id, 'ready', json(start), 'sent', json(stop), 'latency_ns', elapsed, 'reason', reason
    ) ORDER BY id) FROM samples WHERE kind='start'))
) FROM selected b JOIN samples s ON s.kind='batch' AND s.id=b.batch_id;
