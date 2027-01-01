import React, { useEffect, useState } from "react";
import {
  Check,
  EyeOff,
  Minimize2,
  ShieldAlert,
  X,
} from "lucide-react";
import { api, formatBytes } from "../api";
import type {
  CompressPdfResult,
  RedactPdfResult,
  SensitiveTermHit,
} from "../types";

interface PdfRedactModalProps {
  documentId: number;
  fileName: string;
  fileSize: number;
  initialTab?: "redact" | "compress";
  onClose: () => void;
  onRedacted: (res: RedactPdfResult) => void;
  onCompressed: (res: CompressPdfResult) => void;
}

export const PdfRedactModal: React.FC<PdfRedactModalProps> = ({
  documentId,
  fileName,
  fileSize,
  initialTab = "redact",
  onClose,
  onRedacted,
  onCompressed,
}) => {
  const [tab, setTab] = useState<"redact" | "compress">(initialTab);
  const [detected, setDetected] = useState<SensitiveTermHit[]>([]);
  const [selectedTerms, setSelectedTerms] = useState<Set<string>>(new Set());
  const [customTermsText, setCustomTermsText] = useState("");
  const [saveRedactCopy, setSaveRedactCopy] = useState(true);

  const [compressLevel, setCompressLevel] = useState<"balanced" | "strong" | "high">(
    "balanced",
  );
  const [saveCompressCopy, setSaveCompressCopy] = useState(false);

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .detectSensitiveTerms(documentId)
      .then((hits) => {
        setDetected(hits);
        setSelectedTerms(new Set(hits.map((h) => h.value)));
      })
      .catch(() => setDetected([]));
  }, [documentId]);

  const toggleDetected = (val: string) => {
    setSelectedTerms((prev) => {
      const next = new Set(prev);
      if (next.has(val)) next.delete(val);
      else next.add(val);
      return next;
    });
  };

  const handleRunRedact = async (e: React.FormEvent) => {
    e.preventDefault();
    const customList = customTermsText
      .split(/[\n,;]+/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    const allTerms = Array.from(new Set([...Array.from(selectedTerms), ...customList]));

    if (allTerms.length === 0) {
      setError("Bitte wähle mindestens einen sensiblen Begriff zum Schwärzen aus.");
      return;
    }

    setBusy(true);
    setError(null);
    try {
      const res = await api.redactPdfDocument(
        documentId,
        allTerms,
        [],
        saveRedactCopy,
      );
      onRedacted(res);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRunCompress = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const res = await api.compressPdfDocument(
        documentId,
        compressLevel,
        saveCompressCopy,
      );
      onCompressed(res);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card modal-wide" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title-icon">
            {tab === "redact" ? <EyeOff size={17} /> : <Minimize2 size={17} />}
            <h3>PDF-Werkzeuge: {fileName}</h3>
          </div>
          <button type="button" className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body">
          <div className="redact-tabs">
            <button
              type="button"
              className={`filter-pill ${tab === "redact" ? "active" : ""}`}
              onClick={() => {
                setTab("redact");
                setError(null);
              }}
            >
              <EyeOff size={12} /> Echt schwärzen (Redaction)
            </button>
            <button
              type="button"
              className={`filter-pill ${tab === "compress" ? "active" : ""}`}
              onClick={() => {
                setTab("compress");
                setError(null);
              }}
            >
              <Minimize2 size={12} /> PDF komprimieren ({formatBytes(fileSize)})
            </button>
          </div>

          {tab === "redact" ? (
            <form className="settings-form" onSubmit={handleRunRedact}>
              <div className="local-guardrail-box">
                <ShieldAlert size={15} />
                <span>
                  <strong>Echtes Schwärzen (Apple PDFKit):</strong> Betroffene Seiten werden
                  mit 200 DPI gerastert und geschwärzte Stellen dauerhaft aus dem Text-Layer
                  entfernt (nicht mehr markier- oder kopierbar).
                </span>
              </div>

              {detected.length > 0 && (
                <div className="field-label">
                  <span>Automatisch erkannte sensible Daten ({detected.length})</span>
                  <div className="sensitive-chips-list">
                    {detected.map((hit) => {
                      const active = selectedTerms.has(hit.value);
                      return (
                        <button
                          key={hit.value}
                          type="button"
                          className={`sensitive-chip ${active ? "active" : ""}`}
                          onClick={() => toggleDetected(hit.value)}
                        >
                          <span className="sensitive-cat">{hit.category}</span>
                          <code>{hit.value}</code>
                          {active && <Check size={11} />}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              <label className="field-label">
                <span>Weitere Begriffe schwärzen (je Zeile oder kommagetrennt)</span>
                <textarea
                  className="text-input"
                  rows={3}
                  value={customTermsText}
                  onChange={(e) => setCustomTermsText(e.target.value)}
                  placeholder={"z. B. Musterstraße 12\nMax Mustermann\n4.250,00 €"}
                />
              </label>

              <label className="ai-rename-toggle">
                <input
                  type="checkbox"
                  checked={saveRedactCopy}
                  onChange={(e) => setSaveRedactCopy(e.target.checked)}
                />
                <span>
                  Als neue Datei <code>_geschwaerzt.pdf</code> speichern (Original bleibt erhalten)
                </span>
              </label>

              {error && <div className="form-error">{error}</div>}

              <div className="modal-footer">
                <button type="button" className="btn btn-ghost btn-sm" onClick={onClose}>
                  Abbrechen
                </button>
                <button type="submit" className="btn btn-primary btn-sm" disabled={busy}>
                  <EyeOff size={14} />
                  <span>{busy ? "Schwärze PDF…" : "Jetzt dauerhaft schwärzen"}</span>
                </button>
              </div>
            </form>
          ) : (
            <form className="settings-form" onSubmit={handleRunCompress}>
              <p className="muted-copy">
                Verkleinert große gescannte PDFs lokal über Apple PDFKit/CoreGraphics — ideal vor
                dem Teilen per E-Mail oder WhatsApp. Aktuelle Größe:{" "}
                <strong>{formatBytes(fileSize)}</strong>.
              </p>

              <div className="compress-options-grid">
                {(
                  [
                    ["high", "Hochwertig", "170 DPI · Sehr scharf, leichte Verkleinerung"],
                    ["balanced", "Ausgewogen (Empfohlen)", "140 DPI · Optimal für Scans & E-Mail"],
                    ["strong", "Stark komprimiert", "110 DPI · Kleinste Dateigröße"],
                  ] as const
                ).map(([lvl, title, desc]) => (
                  <button
                    key={lvl}
                    type="button"
                    className={`compress-option-card ${compressLevel === lvl ? "active" : ""}`}
                    onClick={() => setCompressLevel(lvl)}
                  >
                    <strong>{title}</strong>
                    <span>{desc}</span>
                  </button>
                ))}
              </div>

              <label className="ai-rename-toggle">
                <input
                  type="checkbox"
                  checked={saveCompressCopy}
                  onChange={(e) => setSaveCompressCopy(e.target.checked)}
                />
                <span>Als neue Datei <code>_komprimiert.pdf</code> speichern (statt Original ersetzen)</span>
              </label>

              {error && <div className="form-error">{error}</div>}

              <div className="modal-footer">
                <button type="button" className="btn btn-ghost btn-sm" onClick={onClose}>
                  Abbrechen
                </button>
                <button type="submit" className="btn btn-primary btn-sm" disabled={busy}>
                  <Minimize2 size={14} />
                  <span>{busy ? "Komprimiere…" : "PDF jetzt komprimieren"}</span>
                </button>
              </div>
            </form>
          )}
        </div>
      </div>
    </div>
  );
};
