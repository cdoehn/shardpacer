-- Preserve every individual measurement independently of result cleanup. The
-- learning index contains the mean and sample count for each comparable series.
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
CREATE TRIGGER timing_insert INSTEAD OF INSERT ON timings BEGIN
    INSERT INTO timing_values VALUES(NEW.attempt_id, CASE
        WHEN typeof(json_extract(NEW.runtime,'$.nanos'))='integer'
         AND NEW.runtime=json_object('quality','measured','nanos',json_extract(NEW.runtime,'$.nanos'))
        THEN json_extract(NEW.runtime,'$.nanos') ELSE NEW.runtime END);
END;
CREATE TRIGGER timing_delete INSTEAD OF DELETE ON timings BEGIN
    DELETE FROM timing_values WHERE attempt_id=OLD.attempt_id;
END;
CREATE TRIGGER timing_replace INSTEAD OF UPDATE OF runtime ON timings BEGIN
    DELETE FROM timing_values WHERE attempt_id=OLD.attempt_id;
    INSERT INTO timings VALUES(NEW.attempt_id,NEW.runtime);
END;
INSERT INTO timings SELECT * FROM legacy_timings;
DROP TABLE legacy_timings;
