import React, { useEffect, useState } from "react";
import {
  Archive,
  CheckCircle2,
  Cpu,
  Database,
  Fingerprint,
  FolderCog,
  FolderSearch,
  HardDrive,
  KeyRound,
  Lock,
  PanelTop,
  Play,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Square,
  Unlock,
  X,
} from "lucide-react";
import { api, FILE_MANAGER_LABEL, IS_MAC, LOCK_SHORTCUT, SORTER_SHORTCUT } from "../api";
import type { AiStatus, SecurityStatus, VaultInfo } from "../types";

interface AiSettingsModalProps {
  aiStatus: AiStatus | null;
  vaultInfo: VaultInfo | null;
  securityStatus: SecurityStatus | null;
  onClose: () => void;
  onSaveSettings: (
    ollamaUrl: string,
    ollamaModel: string,
    confidenceThreshold: number,
  ) => Promise<void>;
  onRefreshStatus: () => Promise<void>;
  onStartOllama: () => Promise<void>;
  onStopOllama: () => Promise<void>;
  onChangeVaultLocation: (newBaseDir: string, migrateExisting: boolean) => Promise<void>;
  onCreateBackup: (destinationDir: string) => Promise<void>;
  onSyncVault: () => Promise<void>;
  onSetHotFolder: (path: string | null) => Promise<void>;
  onScanHotFolderNow: () => Promise<void>;
  onToggleVaultLock: (enabled: boolean) => Promise<void>;
  onSetSecretPin: (pin: string | null) => Promise<void>;
  onUnlockSecrets: () => Promise<void>;
  onLockVault: () => Promise<void>;
  onToggleSorter: () => Promise<void>;
}

export const AiSettingsModal: React.FC<AiSettingsModalProps> = ({
  aiStatus,
  vaultInfo,
  securityStatus,
  onClose,
  onSaveSettings,
  onRefreshStatus,
  onStartOllama,
  onStopOllama,
  onChangeVaultLocation,
  onCreateBackup,
  onSyncVault,
  onSetHotFolder,
  onScanHotFolderNow,
  onToggleVaultLock,
  onSetSecretPin,
  onUnlockSecrets,
  onLockVault,
  onToggleSorter,
}) => {
  const [tab, setTab] = useState<"ai" | "vault" | "security">("ai");
  const [url, setUrl] = useState(aiStatus?.ollama_url ?? "http://127.0.0.1:11434");
  const [model, setModel] = useState(aiStatus?.configured_model ?? "gemma3:4b");
  const [threshold, setThreshold] = useState(
    Math.round((aiStatus?.confidence_threshold ?? 0.65) * 100),
  );
  const [pinDraft, setPinDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const runAction = async (fn: () => Promise<void>) => {
    setError(null);
    setBusy(true);
    try {
      await fn();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    await runAction(() => onSaveSettings(url, model, threshold / 100));
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card modal-wide" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title-icon">
            <Cpu size={17} />
            <h3>Einstellungen — Lokale KI, Tresor & Backup</h3>
          </div>
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Schließen"
          >
            <X size={16} />
          </button>
        </div>

        {/* Clean 3-Tab Switcher */}
        <div className="modal-tabs">
          <button
            type="button"
            className={`modal-tab-btn ${tab === "ai" ? "active" : ""}`}
            onClick={() => setTab("ai")}
          >
            <Cpu size={14} />
            <span>Lokale KI & OCR</span>
          </button>
          <button
            type="button"
            className={`modal-tab-btn ${tab === "vault" ? "active" : ""}`}
            onClick={() => setTab("vault")}
          >
            <FolderCog size={14} />
            <span>Tresor, Hot-Folder & Backup</span>
          </button>
          <button
            type="button"
            className={`modal-tab-btn ${tab === "security" ? "active" : ""}`}
            onClick={() => setTab("security")}
          >
            <Lock size={14} />
            <span>Sicherheit & Sorter</span>
          </button>
        </div>

        <div className="modal-body">
          {error && <div className="form-error">{error}</div>}

          {tab === "ai" ? (
            <>
              <div className="local-guardrail-box">
                <ShieldCheck size={16} />
                <span>
                  <strong>100 % Lokal:</strong> Keine Cloud-APIs, keine Telemetrie. Nur
                  Loopback (<code>127.0.0.1</code>) erlaubt ·{" "}
                  <strong>{vaultInfo?.learned_examples_count ?? 0}</strong> einsortierte
                  Dokumente dienen als Lernbeispiele für präzisere Vorschläge.
                </span>
              </div>

              {/* Current AI Runtime Status + 1-Click Start / Stop Ollama */}
              <div className="status-panel">
                <div className="status-panel-row">
                  <div>
                    <div className="status-label">Lokales Ollama</div>
                    <div className="status-value">
                      <span
                        className={`status-dot ${
                          aiStatus?.active_mode === "ollama" ? "online" : "fallback"
                        }`}
                      />
                      <strong>
                        {aiStatus?.active_mode === "ollama"
                          ? "Lokales Ollama aktiv"
                          : "Regel-Fallback aktiv"}
                      </strong>
                    </div>
                    <p className="status-sub">{aiStatus?.message}</p>
                  </div>

                  <div className="ollama-ctrl-btns">
                    {!aiStatus?.ollama_reachable ? (
                      <button
                        type="button"
                        className="btn btn-success btn-sm"
                        disabled={busy}
                        onClick={() => runAction(onStartOllama)}
                        title="Lokalen Ollama-Dienst direkt aus DocVault starten"
                      >
                        <Play size={13} />
                        <span>Ollama starten</span>
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        disabled={busy}
                        onClick={() => runAction(onStopOllama)}
                        title="Lokalen Ollama-Dienst beenden"
                      >
                        <Square size={12} />
                        <span>Stoppen</span>
                      </button>
                    )}

                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      disabled={busy}
                      onClick={() => runAction(onRefreshStatus)}
                    >
                      <RefreshCw size={13} className={busy ? "spin" : ""} />
                      <span>Prüfen</span>
                    </button>
                  </div>
                </div>

                {aiStatus && aiStatus.available_models.length > 0 && (
                  <div className="model-chips">
                    <span className="status-label">Gefundene lokale Modelle:</span>
                    <div className="chip-row">
                      {aiStatus.available_models.map((m) => (
                        <button
                          key={m}
                          type="button"
                          className={`model-chip ${model === m ? "selected" : ""}`}
                          onClick={() => setModel(m)}
                        >
                          {model === m && <CheckCircle2 size={12} />}
                          {m}
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>

              <form onSubmit={handleSubmit} className="settings-form">
                <div className="meta-grid">
                  <label className="field-label">
                    <span>Lokale Ollama-URL</span>
                    <input
                      type="text"
                      className="text-input"
                      value={url}
                      onChange={(e) => setUrl(e.target.value)}
                      placeholder="http://127.0.0.1:11434"
                      required
                    />
                  </label>

                  <label className="field-label">
                    <span>Ollama-Modell</span>
                    <input
                      type="text"
                      className="text-input"
                      value={model}
                      onChange={(e) => setModel(e.target.value)}
                      placeholder="llama3.2"
                      required
                    />
                  </label>
                </div>

                <label className="field-label">
                  <span>Konfidenz-Schwellenwert für Hervorhebung: {threshold} %</span>
                  <input
                    type="range"
                    min={30}
                    max={95}
                    step={5}
                    value={threshold}
                    onChange={(e) => setThreshold(Number(e.target.value))}
                  />
                </label>

                <div className="settings-actions">
                  <button
                    type="submit"
                    className="btn btn-primary btn-sm"
                    disabled={busy}
                  >
                    {busy ? "Speichere..." : "Einstellungen speichern & testen"}
                  </button>
                </div>
              </form>

              {vaultInfo && (
                <div className="vault-tech-box">
                  <div className="kv-row">
                    <span>
                      <Sparkles size={12} /> Lokales PDF-OCR
                    </span>
                    <code className="mono-wrap">{vaultInfo.ocr_provider}</code>
                  </div>
                  <div className="kv-row">
                    <span>
                      <Database size={12} /> SQLite ({vaultInfo.journal_mode.toUpperCase()} + FTS5)
                    </span>
                    <code className="mono-wrap">{vaultInfo.db_path}</code>
                  </div>
                </div>
              )}
            </>
          ) : tab === "vault" ? (
            <div className="vault-settings-stack">
              {/* 1. Vault Location & Finder Sync */}
              <div className="status-panel">
                <div className="status-label">Speicherort (Lokaler Dokumenten-Tresor)</div>
                <code className="mono-block">{vaultInfo?.base_dir}</code>
                <p className="status-sub">
                  Alle deine Ordner, Dateien (<code>vault/</code>) und die SQLite-Datenbank
                  liegen hier. Du kannst den Tresor jederzeit z. B. nach{" "}
                  <code>~/Documents/DocVault</code> umziehen.
                </p>
                <div className="vault-action-row">
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={busy}
                    onClick={async () => {
                      const picked = await api.pickDirectory(
                        "Neuen Speicherort für deinen DocVault-Tresor wählen",
                      );
                      if (!picked) return;
                      const migrate = window.confirm(
                        `Bestehenden Tresor + Datenbank vollständig nach\n${picked}\nkopieren?\n\nOK = Bestehende Daten mitnehmen\nAbbrechen = Nur neuen/vorhandenen Tresor dort öffnen`,
                      );
                      await runAction(() => onChangeVaultLocation(picked, migrate));
                    }}
                  >
                    <HardDrive size={14} />
                    <span>Speicherort ändern</span>
                  </button>

                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={busy}
                    onClick={() => runAction(onSyncVault)}
                    title={`Erkennt Ordner und Dateien, die du direkt im ${FILE_MANAGER_LABEL} in den Tresor gelegt hast`}
                  >
                    <FolderSearch size={14} />
                    <span>Mit {FILE_MANAGER_LABEL} abgleichen</span>
                  </button>
                </div>
              </div>

              {/* 2. Watched Hot-Folder */}
              <div className="status-panel">
                <div className="status-label">
                  Überwachter Eingangsordner (Hot-Folder für Scanner / iPhone)
                </div>
                <code className="mono-block">
                  {vaultInfo?.hot_folder_path
                    ? vaultInfo.hot_folder_path
                    : "Nicht aktiviert"}
                </code>
                <p className="status-sub">
                  Neue PDF-, Office- oder Textdateien in diesem Ordner werden alle paar
                  Sekunden automatisch in deinen Posteingang importiert (inkl. macOS OCR &
                  SHA-256-Duplikatschutz).
                </p>
                <div className="vault-action-row">
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    disabled={busy}
                    onClick={async () => {
                      const picked = await api.pickDirectory(
                        "Überwachten Eingangsordner (Hot-Folder) wählen",
                      );
                      if (!picked) return;
                      await runAction(() => onSetHotFolder(picked));
                    }}
                  >
                    <FolderCog size={14} />
                    <span>Ordner wählen</span>
                  </button>

                  {vaultInfo?.hot_folder_path && (
                    <>
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        disabled={busy}
                        onClick={() => runAction(onScanHotFolderNow)}
                      >
                        <RefreshCw size={13} />
                        <span>Jetzt prüfen</span>
                      </button>
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        disabled={busy}
                        onClick={() => runAction(() => onSetHotFolder(null))}
                      >
                        <span>Deaktivieren</span>
                      </button>
                    </>
                  )}
                </div>
              </div>

              {/* 3. 1-Click Local Backup */}
              <div className="status-panel">
                <div className="status-label">1-Klick-Backup (Datenbank + alle Dateien)</div>
                <p className="status-sub">
                  Erstellt einen konsistenten Snapshot deiner SQLite-Datenbank (
                  <code>VACUUM INTO</code>) zusammen mit einer vollständigen Kopie aller
                  Ordner und Dokumente.
                </p>
                <div className="vault-action-row">
                  <button
                    type="button"
                    className="btn btn-success btn-sm"
                    disabled={busy}
                    onClick={async () => {
                      const dest = await api.pickDirectory(
                        "Zielordner für das DocVault-Backup wählen (z. B. externe SSD oder iCloud)",
                      );
                      if (!dest) return;
                      await runAction(() => onCreateBackup(dest));
                    }}
                  >
                    <Archive size={14} />
                    <span>Backup jetzt erstellen</span>
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <div className="vault-settings-stack">
              {/* 1. Touch ID Vault Lock & AES-256-GCM Secret Folders */}
              <div className="status-panel">
                <div className="status-panel-row">
                  <div>
                    <div className="status-label">
                      {IS_MAC
                        ? "Touch ID Tresor-Sperre & Secret-Ordner (AES-256-GCM)"
                        : "Tresor-Sperre (PIN) & Secret-Ordner (AES-256-GCM)"}
                    </div>
                    <div className="status-value">
                      <span
                        className={`status-dot ${
                          securityStatus?.vault_lock_enabled ? "online" : "fallback"
                        }`}
                      />
                      <strong>
                        {securityStatus?.vault_lock_enabled
                          ? "App-Sperre beim Start aktiv"
                          : "App-Sperre beim Start aus"}
                      </strong>
                    </div>
                    <p className="status-sub">
                      Biometrie: <strong>{securityStatus?.biometric_label ?? "Touch ID / Mac-Passwort"}</strong> ·{" "}
                      <strong>{securityStatus?.secret_folders_count ?? 0}</strong> Secret-Ordner ·{" "}
                      <strong>{securityStatus?.encrypted_docs_count ?? 0}</strong> lokal AES-256-GCM
                      verschlüsselte Dokumente.
                    </p>
                  </div>
                </div>

                <div className="vault-action-row">
                  <button
                    type="button"
                    className={`btn btn-sm ${
                      securityStatus?.vault_lock_enabled ? "btn-secondary" : "btn-primary"
                    }`}
                    disabled={busy}
                    onClick={() =>
                      runAction(() =>
                        onToggleVaultLock(!(securityStatus?.vault_lock_enabled ?? false)),
                      )
                    }
                  >
                    <Fingerprint size={14} />
                    <span>
                      {securityStatus?.vault_lock_enabled
                        ? "App-Sperre deaktivieren"
                        : IS_MAC
                          ? "App-Sperre per Touch ID aktivieren"
                          : "App-Sperre per PIN aktivieren"}
                    </span>
                  </button>

                  {securityStatus &&
                    securityStatus.secret_folders_count > 0 &&
                    !securityStatus.secret_unlocked && (
                      <button
                        type="button"
                        className="btn btn-success btn-sm"
                        disabled={busy}
                        onClick={() => runAction(onUnlockSecrets)}
                      >
                        <Unlock size={13} />
                        <span>Secret-Ordner entsperren</span>
                      </button>
                    )}

                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={busy}
                    onClick={() =>
                      runAction(async () => {
                        await onLockVault();
                        onClose();
                      })
                    }
                    title={`Tresor & verschlüsselte Ordner sofort sperren (${LOCK_SHORTCUT})`}
                  >
                    <Lock size={13} />
                    <span>Jetzt sperren ({LOCK_SHORTCUT})</span>
                  </button>
                </div>

                <p className="status-sub">
                  Tipp: In der linken Seitenleiste kannst du jeden Ordner per{" "}
                  <strong>Schloss-Symbol</strong> als verschlüsselten <strong>Secret-Ordner</strong>{" "}
                  markieren. Dateien darin liegen echt AES-256-GCM verschlüsselt auf der Platte
                  und bleiben im gesperrten Zustand für Liste, Suche und KI unsichtbar.
                </p>
              </div>

              {/* 2. Optional Fallback PIN */}
              <div className="status-panel">
                <div className="status-label">
                  Optionale Tresor-PIN (zusätzlich zu Touch ID / Mac-Passwort)
                </div>
                <p className="status-sub">
                  Status:{" "}
                  <strong>
                    {securityStatus?.has_pin ? "PIN eingerichtet (SHA-256 gesalzen)" : "Keine PIN gesetzt"}
                  </strong>
                  . Praktisch als schneller Fallback beim Entsperren.
                </p>
                <form
                  className="inline-control"
                  onSubmit={async (e) => {
                    e.preventDefault();
                    if (pinDraft.trim().length < 4) {
                      setError("Bitte mindestens 4 Zeichen für die Tresor-PIN eingeben.");
                      return;
                    }
                    await runAction(async () => {
                      await onSetSecretPin(pinDraft.trim());
                      setPinDraft("");
                    });
                  }}
                >
                  <input
                    type="password"
                    className="text-input"
                    value={pinDraft}
                    onChange={(e) => setPinDraft(e.target.value)}
                    placeholder="Neue PIN (mind. 4 Zeichen)…"
                  />
                  <button
                    type="submit"
                    className="btn btn-primary btn-sm"
                    disabled={busy || pinDraft.trim().length < 4}
                  >
                    <KeyRound size={13} />
                    <span>PIN speichern</span>
                  </button>
                  {securityStatus?.has_pin && (
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      disabled={busy}
                      onClick={() => runAction(() => onSetSecretPin(null))}
                    >
                      <span>Entfernen</span>
                    </button>
                  )}
                </form>
              </div>

              {/* 3. System Tray Sorter & Global Shortcut */}
              <div className="status-panel">
                <div className="status-label">
                  {IS_MAC
                    ? "Menüleisten-Dropzone (Sorter) & Globaler Shortcut"
                    : "System-Tray-Dropzone (Sorter) & Globaler Shortcut"}
                </div>
                <p className="status-sub">
                  DocVault sitzt dezent im System-Tray / in der Menüleiste und lässt sich aus jeder
                  App heraus mit <kbd className="kbd-pill">{SORTER_SHORTCUT}</kbd> aufrufen. Wirf
                  Dateien, Kassenbons, <code>.eml</code>-Mails oder Screenshots aus der
                  Zwischenablage direkt ein, ohne das Hauptfenster öffnen zu müssen.
                </p>
                <div className="vault-action-row">
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={busy}
                    onClick={() => runAction(onToggleSorter)}
                  >
                    <PanelTop size={14} />
                    <span>Sorter-Dropzone jetzt ein-/ausblenden ({SORTER_SHORTCUT})</span>
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
