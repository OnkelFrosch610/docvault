-- Paket 2: Rechnungs-Extraktion & GiroCode, Vertraege & Kuendigungsfristen,
-- Deterministische Smart Rules (Hazel-Style) & Lokale Semantik-Embeddings (Hybrid Search / RAG)

-- 1. Rechnungs- & Zahlungsfelder auf documents
ALTER TABLE documents ADD COLUMN invoice_amount REAL;
ALTER TABLE documents ADD COLUMN invoice_currency TEXT DEFAULT 'EUR';
ALTER TABLE documents ADD COLUMN invoice_vat_amount REAL;
ALTER TABLE documents ADD COLUMN invoice_iban TEXT;
ALTER TABLE documents ADD COLUMN invoice_bic TEXT;
ALTER TABLE documents ADD COLUMN invoice_recipient TEXT;
ALTER TABLE documents ADD COLUMN invoice_reference TEXT;
ALTER TABLE documents ADD COLUMN invoice_number TEXT;
ALTER TABLE documents ADD COLUMN payment_status TEXT NOT NULL DEFAULT 'none'
    CHECK (payment_status IN ('none', 'unpaid', 'paid'));

-- 2. Vertrags- & Kuendigungsfrist-Felder auf documents
ALTER TABLE documents ADD COLUMN is_contract INTEGER NOT NULL DEFAULT 0;
ALTER TABLE documents ADD COLUMN contract_start TEXT;
ALTER TABLE documents ADD COLUMN contract_end TEXT;
ALTER TABLE documents ADD COLUMN notice_period_days INTEGER;
ALTER TABLE documents ADD COLUMN auto_renewal_months INTEGER;
ALTER TABLE documents ADD COLUMN cancel_by_date TEXT;
ALTER TABLE documents ADD COLUMN contract_monthly_cost REAL;

CREATE INDEX IF NOT EXISTS idx_documents_payment_status ON documents(payment_status);
CREATE INDEX IF NOT EXISTS idx_documents_is_contract ON documents(is_contract);
CREATE INDEX IF NOT EXISTS idx_documents_cancel_by_date ON documents(cancel_by_date);

-- 3. Deterministische Regel-Engine (Smart Rules)
CREATE TABLE IF NOT EXISTS smart_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 100,
    match_mode TEXT NOT NULL DEFAULT 'all' CHECK (match_mode IN ('all', 'any')),
    match_filename TEXT NOT NULL DEFAULT '',
    match_text TEXT NOT NULL DEFAULT '',
    match_sender TEXT NOT NULL DEFAULT '',
    match_extension TEXT NOT NULL DEFAULT '',
    target_folder_id INTEGER REFERENCES folders(id) ON DELETE SET NULL,
    set_sender TEXT,
    add_tag_ids_json TEXT NOT NULL DEFAULT '[]',
    rename_pattern TEXT,
    set_action_type TEXT,
    set_action_item TEXT,
    assign_asn INTEGER NOT NULL DEFAULT 0,
    times_applied INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_smart_rules_priority ON smart_rules(enabled DESC, priority ASC, id ASC);

-- 4. Lokale Semantik-Embeddings (fuer Hybrid Search, Aehnlichkeitssuche & lokales RAG)
CREATE TABLE IF NOT EXISTS document_embeddings (
    document_id INTEGER PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    dims INTEGER NOT NULL,
    vector_blob BLOB NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- 5. Neue Starter-Smart-Folder-Ansicht fuer unbezahlte Rechnungen & Standard-Embedding-Modell
INSERT OR IGNORE INTO smart_folders (name, icon, color, filter_json, sort_order) VALUES
    ('Unbezahlte Rechnungen', 'receipt', '#e67700', '{"unpaid_only":true}', 15);

INSERT OR IGNORE INTO app_settings (key, value) VALUES
    ('embedding_model', 'qwen3-embedding:0.6b'),
    ('auto_apply_smart_rules', 'true');
