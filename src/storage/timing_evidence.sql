-- Leave old rows unknown. No rewrite of measurements, reports or aggregates.
ALTER TABLE timing_values ADD COLUMN evidence INTEGER;
DROP TRIGGER IF EXISTS timing_insert;
CREATE TRIGGER timing_insert INSTEAD OF INSERT ON timings BEGIN
    INSERT INTO timing_values(attempt_id,value) VALUES(NEW.attempt_id, CASE
        WHEN typeof(json_extract(NEW.runtime,'$.nanos'))='integer'
         AND NEW.runtime=json_object('quality','measured','nanos',json_extract(NEW.runtime,'$.nanos'))
        THEN json_extract(NEW.runtime,'$.nanos') ELSE NEW.runtime END);
END;
