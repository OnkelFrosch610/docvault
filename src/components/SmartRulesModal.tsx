import React, { useEffect, useState } from "react";
import {
  Check,
  Edit3,
  Eye,
  Play,
  Plus,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { api } from "../api";
import type {
  DocumentSummary,
  FolderTreeNode,
  SmartRule,
  SmartRuleInput,
  Tag,
} from "../types";

interface SmartRulesModalProps {
  rules: SmartRule[];
  flatFolders: FolderTreeNode[];
  allTags: Tag[];
  prefillInput?: SmartRuleInput | null;
  onClose: () => void;
  onCreateRule: (input: SmartRuleInput) => Promise<void>;
  onUpdateRule: (id: number, input: SmartRuleInput) => Promise<void>;
  onDeleteRule: (id: number) => Promise<void>;
  onToggleRule: (id: number, enabled: boolean) => Promise<void>;
  onRunOnInbox: () => Promise<void>;
}

const EMPTY_FORM: SmartRuleInput = {
  name: "",
  enabled: true,
  priority: 100,
  match_mode: "all",
  match_filename: "",
  match_text: "",
  match_sender: "",
  match_extension: "",
  target_folder_id: null,
  set_sender: "",
  add_tag_ids: [],
  rename_pattern: "",
  set_action_type: "",
  set_action_item: "",
  assign_asn: false,
};

export const SmartRulesModal: React.FC<SmartRulesModalProps> = ({
  rules,
  flatFolders,
  allTags,
  prefillInput,
  onClose,
  onCreateRule,
  onUpdateRule,
  onDeleteRule,
  onToggleRule,
  onRunOnInbox,
}) => {
  const [editingId, setEditingId] = useState<number | null>(null);
  const [showForm, setShowForm] = useState(Boolean(prefillInput));
  const [form, setForm] = useState<SmartRuleInput>(prefillInput ?? EMPTY_FORM);
  const [previewMatches, setPreviewMatches] = useState<DocumentSummary[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (prefillInput) {
      setEditingId(null);
      setForm({ ...EMPTY_FORM, ...prefillInput });
      setShowForm(true);
      setPreviewMatches(null);
    }
  }, [prefillInput]);

  const startNew = () => {
    setEditingId(null);
    setForm(EMPTY_FORM);
    setPreviewMatches(null);
    setError(null);
    setShowForm(true);
  };

  const startEdit = (rule: SmartRule) => {
    setEditingId(rule.id);
    setForm({
      name: rule.name,
      enabled: rule.enabled,
      priority: rule.priority,
      match_mode: rule.match_mode,
      match_filename: rule.match_filename,
      match_text: rule.match_text,
      match_sender: rule.match_sender,
      match_extension: rule.match_extension,
      target_folder_id: rule.target_folder_id,
      set_sender: rule.set_sender ?? "",
      add_tag_ids: rule.add_tag_ids,
      rename_pattern: rule.rename_pattern ?? "",
      set_action_type: rule.set_action_type ?? "",
      set_action_item: rule.set_action_item ?? "",
      assign_asn: rule.assign_asn,
    });
    setPreviewMatches(null);
    setError(null);
    setShowForm(true);
  };

  const toggleTagId = (tagId: number) => {
    setForm((prev) => {
      const current = new Set(prev.add_tag_ids ?? []);
      if (current.has(tagId)) current.delete(tagId);
      else current.add(tagId);
      return { ...prev, add_tag_ids: Array.from(current) };
    });
  };

  const handlePreview = async () => {
    setError(null);
    setBusy(true);
    try {
      const matches = await api.previewSmartRule(form);
      setPreviewMatches(matches);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      if (editingId !== null) {
        await onUpdateRule(editingId, form);
      } else {
        await onCreateRule(form);
      }
      setShowForm(false);
      setEditingId(null);
      setPreviewMatches(null);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-card modal-rules-wide"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-title-icon">
            <Zap size={17} />
            <h3>Smart Rules (Automatische Wenn-Dann-Regeln)</h3>
          </div>
          <button type="button" className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body rules-modal-body">
          <div className="rules-toolbar">
            <span className="muted-copy">
              Deterministische Regeln wie Hazel — laufen beim Import in Millisekunden ohne KI-Wartezeit.
            </span>
            <div className="rules-toolbar-btns">
              <button
                type="button"
                className="btn btn-secondary btn-xs"
                disabled={busy || rules.length === 0}
                onClick={async () => {
                  setBusy(true);
                  try {
                    await onRunOnInbox();
                  } finally {
                    setBusy(false);
                  }
                }}
              >
                <Play size={12} />
                <span>Auf Posteingang anwenden</span>
              </button>
              <button
                type="button"
                className="btn btn-primary btn-xs"
                onClick={startNew}
              >
                <Plus size={13} />
                <span>Neue Regel</span>
              </button>
            </div>
          </div>

          {showForm && (
            <form className="rule-editor-card" onSubmit={handleSave}>
              <div className="rule-editor-header">
                <strong>
                  {editingId !== null ? "Regel bearbeiten" : "Neue Smart Rule anlegen"}
                </strong>
                <button
                  type="button"
                  className="icon-btn-xs"
                  onClick={() => setShowForm(false)}
                >
                  <X size={13} />
                </button>
              </div>

              <div className="rule-grid-2">
                <label className="field-label">
                  <span>Regelname *</span>
                  <input
                    type="text"
                    className="text-input"
                    value={form.name}
                    onChange={(e) => setForm({ ...form, name: e.target.value })}
                    placeholder="z. B. Telekom Rechnungen automatisch ablegen"
                    required
                  />
                </label>

                <label className="field-label">
                  <span>Bedingungs-Logik</span>
                  <select
                    className="select-input"
                    value={form.match_mode ?? "all"}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        match_mode: e.target.value as "all" | "any",
                      })
                    }
                  >
                    <option value="all">WENN alle ausgefüllten Bedingungen zutreffen</option>
                    <option value="any">WENN mindestens eine Bedingung zutrifft</option>
                  </select>
                </label>
              </div>

              <div className="rule-section-tag">WENN (Bedingungen)</div>
              <div className="rule-grid-2">
                <label className="field-label">
                  <span>Text enthält Stichwörter (kommagetrennt)</span>
                  <input
                    type="text"
                    className="text-input"
                    value={form.match_text ?? ""}
                    onChange={(e) => setForm({ ...form, match_text: e.target.value })}
                    placeholder="z. B. Telekom, Rechnung"
                  />
                </label>
                <label className="field-label">
                  <span>Absender enthält</span>
                  <input
                    type="text"
                    className="text-input"
                    value={form.match_sender ?? ""}
                    onChange={(e) => setForm({ ...form, match_sender: e.target.value })}
                    placeholder="z. B. Stadtwerke"
                  />
                </label>
                <label className="field-label">
                  <span>Dateiname enthält</span>
                  <input
                    type="text"
                    className="text-input"
                    value={form.match_filename ?? ""}
                    onChange={(e) =>
                      setForm({ ...form, match_filename: e.target.value })
                    }
                    placeholder="z. B. Gehaltsabrechnung"
                  />
                </label>
                <label className="field-label">
                  <span>Dateiendung (optional)</span>
                  <input
                    type="text"
                    className="text-input"
                    value={form.match_extension ?? ""}
                    onChange={(e) =>
                      setForm({ ...form, match_extension: e.target.value })
                    }
                    placeholder="z. B. pdf"
                  />
                </label>
              </div>

              <div className="rule-section-tag">DANN (Aktionen)</div>
              <div className="rule-grid-2">
                <label className="field-label">
                  <span>In Ordner verschieben</span>
                  <select
                    className="select-input"
                    value={form.target_folder_id ?? ""}
                    onChange={(e) =>
                      setForm({
                        ...form,
                        target_folder_id: e.target.value ? Number(e.target.value) : null,
                      })
                    }
                  >
                    <option value="">— Nicht verschieben —</option>
                    {flatFolders.map((f) => (
                      <option key={f.id} value={f.id}>
                        /{f.relativePath}
                      </option>
                    ))}
                  </select>
                </label>

                <label className="field-label">
                  <span>Absender vereinheitlichen (optional)</span>
                  <input
                    type="text"
                    className="text-input"
                    value={form.set_sender ?? ""}
                    onChange={(e) => setForm({ ...form, set_sender: e.target.value })}
                    placeholder="z. B. Telekom Deutschland GmbH"
                  />
                </label>

                <label className="field-label">
                  <span>Umbenennen nach Muster (optional)</span>
                  <input
                    type="text"
                    className="text-input"
                    value={form.rename_pattern ?? ""}
                    onChange={(e) =>
                      setForm({ ...form, rename_pattern: e.target.value })
                    }
                    placeholder="{date}_{sender}_{name}"
                  />
                </label>

                <label className="field-label">
                  <span>Handlungs-Badge setzen (optional)</span>
                  <select
                    className="select-input"
                    value={form.set_action_type ?? ""}
                    onChange={(e) => {
                      const val = e.target.value;
                      setForm({
                        ...form,
                        set_action_type: val || null,
                        set_action_item:
                          val === "archive"
                            ? "Nur Ablage"
                            : val === "pay"
                              ? "Prüfen & überweisen"
                              : val === "review"
                                ? "Prüfen"
                                : null,
                      });
                    }}
                  >
                    <option value="">— Unverändert —</option>
                    <option value="archive">Nur Ablage</option>
                    <option value="pay">Prüfen & überweisen</option>
                    <option value="review">Prüfen</option>
                  </select>
                </label>
              </div>

              {allTags.length > 0 && (
                <div className="rule-tags-picker">
                  <span className="field-label-inline">Tags automatisch zuweisen:</span>
                  <div className="tag-picker-chips">
                    {allTags.map((tag) => {
                      const active = (form.add_tag_ids ?? []).includes(tag.id);
                      return (
                        <button
                          key={tag.id}
                          type="button"
                          className={`tag-toggle-chip ${active ? "active" : ""}`}
                          style={
                            active
                              ? { backgroundColor: tag.color, borderColor: tag.color, color: "#fff" }
                              : { borderColor: tag.color }
                          }
                          onClick={() => toggleTagId(tag.id)}
                        >
                          {tag.name}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              <label className="ai-rename-toggle">
                <input
                  type="checkbox"
                  checked={Boolean(form.assign_asn)}
                  onChange={(e) => setForm({ ...form, assign_asn: e.target.checked })}
                />
                <span>Automatisch nächste Archiv-Seriennummer (ASN) vergeben</span>
              </label>

              {previewMatches !== null && (
                <div className="rule-preview-box">
                  <strong>
                    Vorschau: {previewMatches.length} passende Dokument(e) im Tresor
                  </strong>
                  {previewMatches.length > 0 && (
                    <div className="rule-preview-list">
                      {previewMatches.slice(0, 6).map((d) => (
                        <span key={d.id} className="meta-chip">
                          {d.file_name}
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {error && <div className="form-error">{error}</div>}

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  disabled={busy}
                  onClick={handlePreview}
                >
                  <Eye size={13} />
                  <span>Vorschau testen</span>
                </button>
                <button
                  type="submit"
                  className="btn btn-primary btn-sm"
                  disabled={busy}
                >
                  <Check size={14} />
                  <span>Regel speichern</span>
                </button>
              </div>
            </form>
          )}

          {/* Existing Rules List */}
          <div className="rules-list">
            {rules.length === 0 ? (
              <div className="empty-tree-box">
                <p>
                  Noch keine Smart Rules angelegt. Beispiel: Wenn Text „Telekom, Rechnung“ enthält →
                  sofort in `/Finanzen/Rechnungen` ablegen & Tag „Steuer 2026“ setzen.
                </p>
              </div>
            ) : (
              rules.map((rule) => (
                <div
                  key={rule.id}
                  className={`rule-list-card ${rule.enabled ? "" : "disabled"}`}
                >
                  <label className="rule-toggle-switch" title="Regel aktivieren/deaktivieren">
                    <input
                      type="checkbox"
                      checked={rule.enabled}
                      onChange={(e) => onToggleRule(rule.id, e.target.checked)}
                    />
                  </label>
                  <div className="rule-list-body">
                    <div className="rule-list-top">
                      <strong>{rule.name}</strong>
                      <span className="counter-pill">
                        {rule.times_applied}× angewendet
                      </span>
                    </div>
                    <div className="rule-list-summary">
                      <span>
                        <strong>Wenn:</strong>{" "}
                        {[
                          rule.match_text && `Text "${rule.match_text}"`,
                          rule.match_sender && `Absender "${rule.match_sender}"`,
                          rule.match_filename && `Datei "${rule.match_filename}"`,
                          rule.match_extension && `.${rule.match_extension}`,
                        ]
                          .filter(Boolean)
                          .join(rule.match_mode === "any" ? " ODER " : " UND ")}
                      </span>
                      <span>
                        <strong>Dann:</strong>{" "}
                        {[
                          rule.target_folder_path && `→ /${rule.target_folder_path}`,
                          rule.set_sender && `Absender: ${rule.set_sender}`,
                          rule.add_tag_ids.length > 0 &&
                            `+${rule.add_tag_ids.length} Tag(s)`,
                          rule.rename_pattern && `Muster: ${rule.rename_pattern}`,
                          rule.assign_asn && "+ASN",
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </span>
                    </div>
                  </div>
                  <div className="rule-list-actions">
                    <button
                      type="button"
                      className="icon-btn-xs"
                      onClick={() => startEdit(rule)}
                      title="Regel bearbeiten"
                    >
                      <Edit3 size={13} />
                    </button>
                    <button
                      type="button"
                      className="icon-btn-xs danger"
                      onClick={() => onDeleteRule(rule.id)}
                      title="Regel löschen"
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
