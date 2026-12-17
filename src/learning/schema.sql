CREATE TABLE IF NOT EXISTS learning_hosts(host TEXT PRIMARY KEY, hardware TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS learning_classes(
    host TEXT NOT NULL, worker TEXT NOT NULL, class TEXT NOT NULL, PRIMARY KEY(host,worker));
-- Keys are proved at admission only. Old test proofs never populate this map.
CREATE TABLE IF NOT EXISTS runtime_keys(
    runtime_key TEXT PRIMARY KEY, source TEXT NOT NULL, adapter TEXT NOT NULL,
    nodeid TEXT NOT NULL, parameters TEXT NOT NULL, blocked INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS runtime_aliases(
    test_id TEXT PRIMARY KEY, runtime_key TEXT REFERENCES runtime_keys
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS by_runtime_key ON runtime_aliases(runtime_key);
CREATE TABLE IF NOT EXISTS learning_context(
    attempt TEXT PRIMARY KEY REFERENCES attempts(attempt_id), test TEXT NOT NULL, host TEXT NOT NULL,
    profile TEXT NOT NULL, environment TEXT NOT NULL, started TEXT, runtime_version INTEGER NOT NULL DEFAULT 0);
-- One alignment per monotonic boot domain, never one per result. Within a
-- domain the runner's monotonic clock decides, even after a wall-clock step.
CREATE TABLE IF NOT EXISTS learning_clocks(
    domain TEXT PRIMARY KEY, origin_ns INTEGER NOT NULL
) WITHOUT ROWID;
CREATE VIEW IF NOT EXISTS learning_ends AS
    SELECT r.attempt_id,coalesce(json_extract(r.delivery,'$.measured_end_ns'),
        k.origin_ns + json_extract(r.delivery,'$.phases[#-1].end.nanos'),
        json_extract(r.delivery,'$.adapter_report.measured_end_unix_ns'),
        json_extract(r.delivery,'$.phases[#-1].end.nanos'),0) AS measured_ns
    FROM results r LEFT JOIN learning_clocks k
        ON k.domain=json_extract(r.delivery,'$.phases[#-1].end.domain');
CREATE TABLE IF NOT EXISTS learning_latest(
    test TEXT NOT NULL, host TEXT NOT NULL, profile TEXT NOT NULL, environment TEXT NOT NULL,
    duration_ns INTEGER NOT NULL, samples INTEGER NOT NULL,
    measured_ns INTEGER NOT NULL DEFAULT 0, grant_seq INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY(test,host,profile,environment));
CREATE INDEX IF NOT EXISTS latest_by_host ON learning_latest(host,profile,environment,test);
CREATE TABLE IF NOT EXISTS learning_marks(
    test TEXT NOT NULL, host TEXT NOT NULL, profile TEXT NOT NULL, environment TEXT NOT NULL,
    requested INTEGER NOT NULL, PRIMARY KEY(test,host,profile,environment));
CREATE TABLE IF NOT EXISTS learning_claims(
    batch TEXT NOT NULL, unit INTEGER NOT NULL, test TEXT NOT NULL, host TEXT NOT NULL,
    profile TEXT NOT NULL, environment TEXT NOT NULL, learning INTEGER NOT NULL,
    PRIMARY KEY(batch,unit,test));
CREATE INDEX IF NOT EXISTS learning_claim_series ON learning_claims(test,host,profile,environment);
CREATE TABLE IF NOT EXISTS learning_policy(
    id INTEGER PRIMARY KEY CHECK(id=1), tolerance_minutes INTEGER NOT NULL CHECK(tolerance_minutes>=0));
INSERT OR IGNORE INTO learning_policy VALUES(1,30);
CREATE TABLE IF NOT EXISTS learning_stops(
    attempt TEXT PRIMARY KEY REFERENCES learning_context(attempt), reference_host TEXT NOT NULL,
    reference_profile TEXT NOT NULL, reference_ns INTEGER NOT NULL, factor REAL, samples INTEGER NOT NULL,
    elapsed_ns INTEGER NOT NULL, reason TEXT NOT NULL, confirmed INTEGER NOT NULL DEFAULT 0);

CREATE TABLE IF NOT EXISTS learning_active(
    attempt TEXT PRIMARY KEY REFERENCES learning_context(attempt));
CREATE TABLE IF NOT EXISTS learning_replacements(
    attempt TEXT PRIMARY KEY REFERENCES learning_context(attempt), batch TEXT NOT NULL,
    host TEXT NOT NULL, slot TEXT NOT NULL, profile TEXT NOT NULL, UNIQUE(host,slot));
CREATE TABLE IF NOT EXISTS learning_stop_routes(
    attempt TEXT PRIMARY KEY REFERENCES learning_stops(attempt), host TEXT NOT NULL, slot TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS learning_issued(
    attempt TEXT PRIMARY KEY REFERENCES learning_stops(attempt));
