CREATE TABLE IF NOT EXISTS audit_chain (sequence INTEGER PRIMARY KEY, previous_hash TEXT NOT NULL, event_hash TEXT NOT NULL, envelope TEXT NOT NULL);
