-- Health checks and what happened. Times are Unix seconds.

-- One row per check. Kept for 7 days.
CREATE TABLE checks (
    service_id TEXT    NOT NULL,
    at         INTEGER NOT NULL,
    ok         INTEGER NOT NULL,
    latency_ms INTEGER,
    code       INTEGER,
    error      TEXT
);
CREATE INDEX checks_by_service_time ON checks (service_id, at);
CREATE INDEX checks_by_time ON checks (at);

-- Status changes (down, back up, slow, normal) and config changes, for the
-- activity list. The service name is copied in, so renames do not rewrite
-- history. Kept for 30 days.
CREATE TABLE events (
    id         INTEGER PRIMARY KEY,
    at         INTEGER NOT NULL,
    service_id TEXT,
    kind       TEXT    NOT NULL,
    title      TEXT    NOT NULL,
    detail     TEXT
);
CREATE INDEX events_by_time ON events (at);
CREATE INDEX events_by_service ON events (service_id, at);
