-- The version of a config file before each save from the browser editor,
-- so a bad save can be undone. The last 30 per file are kept.
CREATE TABLE config_backups (
    id    INTEGER PRIMARY KEY,
    at    INTEGER NOT NULL,
    actor TEXT,
    path  TEXT    NOT NULL,
    text  TEXT    NOT NULL
);
CREATE INDEX config_backups_by_path ON config_backups (path, id);
