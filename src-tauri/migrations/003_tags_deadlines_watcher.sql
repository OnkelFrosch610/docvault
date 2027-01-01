-- Migration 003: Tags, deadlines (due_date / due_label), AI tag & deadline suggestions, hot-folder setting

ALTER TABLE documents ADD COLUMN due_date TEXT NULL;
ALTER TABLE documents ADD COLUMN due_label TEXT NULL;

CREATE INDEX IF NOT EXISTS idx_documents_due_date
    ON documents (due_date);

ALTER TABLE ai_suggestions ADD COLUMN suggested_due_date TEXT NULL;
ALTER TABLE ai_suggestions ADD COLUMN suggested_due_label TEXT NULL;
ALTER TABLE ai_suggestions ADD COLUMN suggested_tags TEXT NULL;

CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color TEXT NOT NULL DEFAULT '#3b5bdb',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE IF NOT EXISTS document_tags (
    document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (document_id, tag_id)
);

CREATE INDEX IF NOT EXISTS idx_document_tags_tag_id
    ON document_tags (tag_id);

INSERT OR IGNORE INTO app_settings (key, value) VALUES
    ('hot_folder_path', ''),
    ('auto_start_ollama', 'false');
