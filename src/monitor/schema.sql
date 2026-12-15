CREATE TABLE IF NOT EXISTS monitor_focus(
    generation INTEGER PRIMARY KEY, previous TEXT, batch_id TEXT, cause TEXT NOT NULL, at_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS monitor_clock(
    batch_id TEXT PRIMARY KEY, admitted_ms INTEGER NOT NULL, focused_since_ms INTEGER,
    focus_ms INTEGER NOT NULL DEFAULT 0, closed_ms INTEGER
);
CREATE TRIGGER IF NOT EXISTS monitor_admit AFTER INSERT ON batches BEGIN
    INSERT INTO monitor_clock(batch_id,admitted_ms) VALUES(NEW.batch_id,CAST(unixepoch('subsec')*1000 AS INTEGER));
END;
CREATE TRIGGER IF NOT EXISTS monitor_close AFTER UPDATE OF open ON batches WHEN OLD.open AND NOT NEW.open BEGIN
    UPDATE monitor_clock SET closed_ms=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE batch_id=NEW.batch_id;
END;
CREATE TRIGGER IF NOT EXISTS monitor_change_focus AFTER INSERT ON monitor_focus BEGIN
    UPDATE monitor_clock SET focus_ms=focus_ms+max(0,NEW.at_ms-focused_since_ms),focused_since_ms=NULL
        WHERE batch_id=NEW.previous AND focused_since_ms IS NOT NULL;
    UPDATE monitor_clock SET focused_since_ms=NEW.at_ms WHERE batch_id=NEW.batch_id;
END;
CREATE INDEX IF NOT EXISTS monitor_attempt_selector ON attempts(batch_id,json_extract(start,'$.selector'));
