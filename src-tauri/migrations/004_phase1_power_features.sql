-- Migration 004: Phase 1 Power Features
-- 1) AI 3-sentence summary & action-item badge
-- 2) Safe App Trash (soft delete + restore)
-- 3) Archive Serial Numbers (ASN)
-- 4) Document Notes & Cross-References (Links)
-- 5) Smart Folders (Saved Views)

ALTER TABLE documents ADD COLUMN summary TEXT NULL;
ALTER TABLE documents ADD COLUMN action_item TEXT NULL;
ALTER TABLE documents ADD COLUMN action_type TEXT NULL;
ALTER TABLE documents ADD COLUMN asn INTEGER NULL;
ALTER TABLE documents ADD COLUMN deleted_at TEXT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS idx_documents_asn
    ON documents (asn) WHERE asn IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_documents_deleted_at
    ON documents (deleted_at);

CREATE INDEX IF NOT EXISTS idx_documents_action_type
    ON documents (action_type);

ALTER TABLE ai_suggestions ADD COLUMN suggested_summary TEXT NULL;
ALTER TABLE ai_suggestions ADD COLUMN suggested_action_item TEXT NULL;
ALTER TABLE ai_suggestions ADD COLUMN suggested_action_type TEXT NULL;

CREATE TABLE IF NOT EXISTS document_notes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_document_notes_doc
    ON document_notes (document_id);

CREATE TABLE IF NOT EXISTS document_links (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    target_document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    relation_label TEXT NOT NULL DEFAULT 'Verknüpft',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE(source_document_id, target_document_id)
);

CREATE INDEX IF NOT EXISTS idx_document_links_src
    ON document_links (source_document_id);

CREATE INDEX IF NOT EXISTS idx_document_links_tgt
    ON document_links (target_document_id);

CREATE TABLE IF NOT EXISTS smart_folders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    icon TEXT NOT NULL DEFAULT 'filter',
    color TEXT NOT NULL DEFAULT '#3b5bdb',
    filter_json TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Starter Smart Folders for immediate value
INSERT OR IGNORE INTO smart_folders (name, icon, color, filter_json, sort_order) VALUES
    ('Handlungsbedarf', 'bell', '#e67700', '{"action_required_only":true}', 10),
    ('Fristen (30 Tage)', 'clock', '#d6336c', '{"due_within_days":30}', 20),
    ('Ohne Tags', 'tag', '#0ca678', '{"without_tags":true}', 30);
