-- Preserve every individual measurement independently of result cleanup. The
-- learning index stores the newest eligible value for each comparable series.
-- Keep measured integer nanoseconds in native form, with full JSON for estimates,
-- bounds, noncanonical input and numbers outside SQLite's signed integer range.
ALTER TABLE timings RENAME TO legacy_timings;
CREATE TABLE timing_values(
    attempt_id TEXT PRIMARY KEY REFERENCES results,
    value NOT NULL
) WITHOUT ROWID;
CREATE VIEW timings AS
    SELECT attempt_id, CASE typeof(value)
        WHEN 'integer' THEN json_object('quality','measured','nanos',value)
        ELSE value END AS runtime
    FROM timing_values;
CREATE TRIGGER timing_delete INSTEAD OF DELETE ON timings BEGIN
    DELETE FROM timing_values WHERE attempt_id=OLD.attempt_id;
END;
CREATE TRIGGER timing_replace INSTEAD OF UPDATE OF runtime ON timings BEGIN
    DELETE FROM timing_values WHERE attempt_id=OLD.attempt_id;
    INSERT INTO timings VALUES(NEW.attempt_id,NEW.runtime);
END;
