-- Paket 3: Touch ID Tresor-Sperre & AES-256-GCM verschluesselte Secret-Ordner

ALTER TABLE folders ADD COLUMN is_secret INTEGER NOT NULL DEFAULT 0;
ALTER TABLE documents ADD COLUMN is_encrypted INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_folders_is_secret ON folders(is_secret);
CREATE INDEX IF NOT EXISTS idx_documents_is_encrypted ON documents(is_encrypted);

INSERT OR IGNORE INTO app_settings (key, value) VALUES
    ('vault_lock_enabled', 'false'),
    ('global_shortcut', 'Alt+Shift+D');
