-- DocVault initial schema (SQLite WAL + FTS5)

CREATE TABLE IF NOT EXISTS folders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id INTEGER NULL REFERENCES folders(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    disk_path TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_folders_parent_name_ci
    ON folders (COALESCE(parent_id, -1), lower(name));

CREATE INDEX IF NOT EXISTS idx_folders_parent_id
    ON folders (parent_id);

CREATE TABLE IF NOT EXISTS documents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id INTEGER NULL REFERENCES folders(id) ON DELETE SET NULL,
    file_name TEXT NOT NULL,
    disk_path TEXT NOT NULL UNIQUE,
    mime_type TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    sha256 TEXT NOT NULL UNIQUE,
    extracted_text TEXT NOT NULL DEFAULT '',
    doc_date TEXT NULL,
    sender TEXT NULL,
    status TEXT NOT NULL DEFAULT 'inbox' CHECK (status IN ('inbox', 'suggested', 'filed')),
    needs_ocr INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_documents_folder_id
    ON documents (folder_id);

CREATE INDEX IF NOT EXISTS idx_documents_status
    ON documents (status);

CREATE INDEX IF NOT EXISTS idx_documents_sha256
    ON documents (sha256);

CREATE TABLE IF NOT EXISTS ai_suggestions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    suggested_folder_id INTEGER NULL REFERENCES folders(id) ON DELETE SET NULL,
    confidence REAL NOT NULL DEFAULT 0.0 CHECK (confidence >= 0.0 AND confidence <= 1.0),
    doc_date TEXT NULL,
    sender TEXT NULL,
    reasoning TEXT NOT NULL DEFAULT '',
    source TEXT NOT NULL DEFAULT 'fallback' CHECK (source IN ('ollama', 'fallback')),
    decision TEXT NOT NULL DEFAULT 'pending' CHECK (decision IN ('pending', 'accepted', 'overridden', 'ignored')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    decided_at TEXT NULL
);

CREATE INDEX IF NOT EXISTS idx_ai_suggestions_document_id
    ON ai_suggestions (document_id);

CREATE INDEX IF NOT EXISTS idx_ai_suggestions_decision
    ON ai_suggestions (decision);

-- Full-text search index over file_name, sender, and extracted_text
CREATE VIRTUAL TABLE IF NOT EXISTS documents_fts USING fts5(
    file_name,
    sender,
    extracted_text,
    content='documents',
    content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

-- Keep FTS5 synchronized with documents table
CREATE TRIGGER IF NOT EXISTS documents_ai AFTER INSERT ON documents BEGIN
    INSERT INTO documents_fts(rowid, file_name, sender, extracted_text)
    VALUES (new.id, new.file_name, COALESCE(new.sender, ''), new.extracted_text);
END;

CREATE TRIGGER IF NOT EXISTS documents_ad AFTER DELETE ON documents BEGIN
    INSERT INTO documents_fts(documents_fts, rowid, file_name, sender, extracted_text)
    VALUES ('delete', old.id, old.file_name, COALESCE(old.sender, ''), old.extracted_text);
END;

CREATE TRIGGER IF NOT EXISTS documents_au AFTER UPDATE OF file_name, sender, extracted_text ON documents BEGIN
    INSERT INTO documents_fts(documents_fts, rowid, file_name, sender, extracted_text)
    VALUES ('delete', old.id, old.file_name, COALESCE(old.sender, ''), old.extracted_text);
    INSERT INTO documents_fts(rowid, file_name, sender, extracted_text)
    VALUES (new.id, new.file_name, COALESCE(new.sender, ''), new.extracted_text);
END;

-- Local-only configuration store
CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

INSERT OR IGNORE INTO app_settings (key, value) VALUES
    ('ollama_url', 'http://127.0.0.1:11434'),
    ('ollama_model', 'gemma3:4b'),
    ('confidence_threshold', '0.65');
