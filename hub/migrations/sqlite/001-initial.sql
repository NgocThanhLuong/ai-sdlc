CREATE TABLE IF NOT EXISTS records (kind TEXT NOT NULL, id TEXT NOT NULL, project_id TEXT NOT NULL, revision INTEGER NOT NULL, data TEXT NOT NULL, PRIMARY KEY(kind,id));
CREATE INDEX IF NOT EXISTS records_project ON records(project_id,kind);
CREATE TABLE IF NOT EXISTS record_versions (kind TEXT NOT NULL, id TEXT NOT NULL, revision INTEGER NOT NULL, data TEXT NOT NULL, PRIMARY KEY(kind,id,revision));
CREATE TABLE IF NOT EXISTS events (sequence INTEGER PRIMARY KEY AUTOINCREMENT, project_id TEXT NOT NULL, entity_id TEXT NOT NULL, actor TEXT NOT NULL, action TEXT NOT NULL, payload TEXT NOT NULL, occurred_at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS credentials (token_hash TEXT PRIMARY KEY, subject TEXT NOT NULL, role TEXT NOT NULL, project_id TEXT NOT NULL);
