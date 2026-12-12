CREATE TABLE app_config (
    key TEXT PRIMARY KEY,
    payload TEXT NOT NULL
);
CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    created INTEGER NOT NULL,
    queue_order INTEGER NOT NULL,
    in_history INTEGER NOT NULL,
    payload TEXT NOT NULL
);
CREATE INDEX tasks_queue ON tasks(queue_order, created);
PRAGMA user_version = 1;
