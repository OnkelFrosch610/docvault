import React, { useEffect, useState } from "react";
import {
  Archive,
  Check,
  FilePlus2,
  FileSpreadsheet,
  FolderInput,
  Layers,
  RefreshCw,
  Share,
  Sparkles,
  Tag as TagIcon,
  Trash2,
  Wand2,
  X,
} from "lucide-react";
import type {
  BatchSuggestionDecision,
  DocumentStatus,
  DocumentSummary,
  FolderTreeNode,
  Tag,
} from "../types";

interface BatchInspectorProps {
  selectedDocuments: DocumentSummary[];
  flatFolders: FolderTreeNode[];
  allTags: Tag[];
  confidenceThreshold: number;
  isBusy: boolean;
  onClearSelection: () => void;
  onClassifySelected: (documentIds: number[]) => void;
  onApplyBatchSuggestions: (decisions: BatchSuggestionDecision[]) => void;
  onMoveBatchToFolder: (documentIds: number[], targetFolderId: number | null) => void;
  onMergePdfs: (documentIds: number[], mergedFileName: string) => void;
  onAddTagToBatch: (documentIds: number[], tagId: number) => void;
  onExportBatchZip: (documentIds: number[], defaultName: string) => void;
  onExportTaxBundle: (documentIds: number[], defaultName: string) => void;
  onShareDocuments: (documentIds: number[], anchorEl: HTMLElement | null) => void;
  onDeleteBatch: (documentIds: number[]) => void;
}

const STATUS_LABELS: Record<DocumentStatus, string> = {
  inbox: "Inbox",
  suggested: "Vorschlag",
  filed: "Einsortiert",
};

export const BatchInspector: React.FC<BatchInspectorProps> = ({
  selectedDocuments,
  flatFolders,
  allTags,
  confidenceThreshold,
  isBusy,
  onClearSelection,
  onClassifySelected,
  onApplyBatchSuggestions,
  onMoveBatchToFolder,
  onMergePdfs,
  onAddTagToBatch,
  onExportBatchZip,
  onExportTaxBundle,
  onShareDocuments,
  onDeleteBatch,
}) => {
  // Per-suggestion optional folder override chosen inline before clicking "Alle einsortieren"
  const [folderOverrides, setFolderOverrides] = useState<Record<number, number | null>>({});
  const [applyAiRenames, setApplyAiRenames] = useState(true);
  const [selectedTagId, setSelectedTagId] = useState<string>("");
  const [bulkMoveTarget, setBulkMoveTarget] = useState<string>(() =>
    flatFolders[0] ? String(flatFolders[0].id) : "inbox",
  );

  const pdfDocs = selectedDocuments.filter((d) =>
    d.file_name.toLowerCase().endsWith(".pdf"),
  );

  useEffect(() => {
    setBulkMoveTarget((prev) => {
      if (prev !== "inbox" && flatFolders.some((f) => String(f.id) === prev)) {
        return prev;
      }
      return flatFolders[0] ? String(flatFolders[0].id) : "inbox";
    });
  }, [flatFolders]);

  // Reset overrides when selected documents change significantly
  useEffect(() => {
    const validSuggestionIds = new Set(
      selectedDocuments
        .map((d) => d.pending_suggestion?.id)
        .filter((id): id is number => typeof id === "number"),
    );
    setFolderOverrides((prev) => {
      const next: Record<number, number | null> = {};
      for (const [k, v] of Object.entries(prev)) {
        const num = Number(k);
        if (validSuggestionIds.has(num)) {
          next[num] = v;
        }
      }
      return next;
    });
  }, [selectedDocuments]);

  const docIds = selectedDocuments.map((d) => d.id);
  const docsWithPending = selectedDocuments.filter((d) => d.pending_suggestion !== null);
  const docsWithNameSuggestions = docsWithPending.filter(
    (d) =>
      Boolean(d.pending_suggestion?.suggested_file_name) &&
      d.pending_suggestion?.suggested_file_name?.toLowerCase() !== d.file_name.toLowerCase(),
  );

  const actionableDecisions: BatchSuggestionDecision[] = [];
  for (const doc of docsWithPending) {
    const sug = doc.pending_suggestion!;
    const hasOverride = Object.prototype.hasOwnProperty.call(folderOverrides, sug.id);
    const chosenFolderId = hasOverride
      ? folderOverrides[sug.id]
      : sug.suggested_folder_id;

    if (chosenFolderId !== null && chosenFolderId !== undefined) {
      if (hasOverride && chosenFolderId !== sug.suggested_folder_id) {
        actionableDecisions.push({
          suggestion_id: sug.id,
          decision: "overridden",
          override_folder_id: chosenFolderId,
          apply_rename: applyAiRenames,
        });
      } else {
        actionableDecisions.push({
          suggestion_id: sug.id,
          decision: "accepted",
          override_folder_id: null,
          apply_rename: applyAiRenames,
        });
      }
    }
  }

  const handleIgnoreAllSuggestions = () => {
    const ignoreDecisions: BatchSuggestionDecision[] = docsWithPending.map((d) => ({
      suggestion_id: d.pending_suggestion!.id,
      decision: "ignored",
      override_folder_id: null,
    }));
    if (ignoreDecisions.length > 0) {
      onApplyBatchSuggestions(ignoreDecisions);
    }
  };

  return (
    <aside className="pane pane-right">
      <div className="inspector-scroll">
        {/* Header */}
        <div className="batch-header">
          <div className="batch-header-title">
            <span className="batch-count-badge">
              <Layers size={14} />
              {selectedDocuments.length}
            </span>
            <div>
              <h3>{selectedDocuments.length} Dokumente ausgewählt</h3>
              <span className="batch-subtitle">
                Sammel-Analyse & gemeinsames Einsortieren
              </span>
            </div>
          </div>
          <button
            type="button"
            className="icon-btn"
            onClick={onClearSelection}
            title="Auswahl aufheben (Esc)"
          >
            <X size={16} />
          </button>
        </div>

        {/* Step 1: Analyze all selected documents */}
        <div className="ai-card ai-card-pending">
          <div className="ai-card-header">
            <div className="ai-card-title">
              <Sparkles size={15} />
              <span>1. Lokale KI-Analyse</span>
            </div>
            <span className="char-counter">
              {docsWithPending.length}/{selectedDocuments.length} geprüft
            </span>
          </div>

          <p className="ai-empty-hint">
            Analysiert alle {selectedDocuments.length} markierten Dokumente nacheinander lokal
            (inkl. macOS Vision OCR bei Scan-PDFs) und schlägt für jedes den passenden Ordner vor.
          </p>

          <button
            type="button"
            className="btn btn-primary btn-full"
            disabled={isBusy}
            onClick={() => onClassifySelected(docIds)}
          >
            {isBusy ? (
              <>
                <RefreshCw size={15} className="spin" />
                <span>Analysiere {selectedDocuments.length} Dokumente...</span>
              </>
            ) : (
              <>
                <Sparkles size={15} />
                <span>
                  {docsWithPending.length === selectedDocuments.length
                    ? `Alle ${selectedDocuments.length} erneut analysieren`
                    : `Alle ${selectedDocuments.length} Dokumente analysieren`}
                </span>
              </>
            )}
          </button>
        </div>

        {/* Step 2: Review & One-Click Batch Sort */}
        <div className="inspector-section">
          <div className="section-heading-row">
            <span className="section-heading">2. Vorschläge prüfen & einsortieren</span>
            <span className="char-counter">
              {actionableDecisions.length} bereit
            </span>
          </div>

          {actionableDecisions.length > 0 && (
            <div className="batch-primary-actions">
              {docsWithNameSuggestions.length > 0 && (
                <label className="ai-rename-toggle batch-rename-toggle">
                  <input
                    type="checkbox"
                    checked={applyAiRenames}
                    onChange={(e) => setApplyAiRenames(e.target.checked)}
                  />
                  <span>
                    KI-Dateinamen mit übernehmen ({docsWithNameSuggestions.length})
                  </span>
                </label>
              )}
              <button
                type="button"
                className="btn btn-success btn-full"
                disabled={isBusy}
                onClick={() => onApplyBatchSuggestions(actionableDecisions)}
              >
                <Check size={15} />
                <span>
                  Alle {actionableDecisions.length}{" "}
                  {actionableDecisions.length === 1 ? "Vorschlag" : "Vorschläge"} jetzt
                  einsortieren
                </span>
              </button>
              <button
                type="button"
                className="btn btn-ghost btn-sm btn-full"
                disabled={isBusy}
                onClick={handleIgnoreAllSuggestions}
              >
                <X size={13} />
                <span>Vorschläge ignorieren</span>
              </button>
            </div>
          )}

          <div className="batch-doc-list">
            {selectedDocuments.map((doc) => {
              const sug = doc.pending_suggestion;
              const confPct = sug ? Math.round(sug.confidence * 100) : 0;
              const confClass =
                sug && sug.confidence >= confidenceThreshold
                  ? "high"
                  : sug && sug.confidence >= 0.45
                    ? "medium"
                    : "low";
              const effectiveFolderId = sug
                ? Object.prototype.hasOwnProperty.call(folderOverrides, sug.id)
                  ? folderOverrides[sug.id]
                  : sug.suggested_folder_id
                : null;

              return (
                <div key={doc.id} className="batch-doc-card">
                  <div className="batch-doc-top">
                    <span className="batch-doc-name" title={doc.file_name}>
                      {doc.file_name}
                    </span>
                    <span className={`status-badge status-${doc.status}`}>
                      {STATUS_LABELS[doc.status]}
                    </span>
                  </div>

                  {sug ? (
                    <div className="batch-doc-suggestion">
                      <div className="batch-sug-meta">
                        <span className={`conf-pill conf-text-${confClass}`}>
                          {confPct} % Konfidenz
                        </span>
                        <span className="source-pill">
                          {sug.source === "ollama" ? "Ollama" : "Fallback"}
                        </span>
                      </div>

                      <select
                        className="select-input select-compact"
                        value={effectiveFolderId !== null ? String(effectiveFolderId) : ""}
                        onChange={(e) => {
                          const val = e.target.value ? Number(e.target.value) : null;
                          setFolderOverrides((prev) => ({ ...prev, [sug.id]: val }));
                        }}
                      >
                        <option value="">— Keinen Zielordner gewählt —</option>
                        {flatFolders.map((f) => (
                          <option key={f.id} value={f.id}>
                            /{f.relativePath}
                          </option>
                        ))}
                      </select>

                      <div className="batch-sug-reason" title={sug.reasoning}>
                        {sug.reasoning}
                      </div>

                      {applyAiRenames &&
                        sug.suggested_file_name &&
                        sug.suggested_file_name.toLowerCase() !== doc.file_name.toLowerCase() && (
                          <div className="batch-rename-preview" title="Neuer Dateiname beim Einsortieren">
                            <Wand2 size={11} />
                            <span>→ {sug.suggested_file_name}</span>
                          </div>
                        )}
                    </div>
                  ) : (
                    <div className="batch-doc-idle">
                      {doc.folder_path
                        ? `Aktuell in: /${doc.folder_path}`
                        : "Noch kein Vorschlag — oben auf „Analysieren“ klicken"}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>

        {/* Manual bulk tools: PDF Merge, Share, Tag, ZIP Export, Move, Delete */}
        <div className="inspector-section">
          <div className="section-heading">Werkzeuge für Auswahl</div>

          {pdfDocs.length >= 2 && (
            <button
              type="button"
              className="btn btn-accent btn-sm btn-full"
              disabled={isBusy}
              onClick={() => {
                const name = window.prompt(
                  `${pdfDocs.length} PDFs zu einer neuen Datei zusammenfügen — Dateiname:`,
                  `Zusammengefuegt_${new Date().toISOString().slice(0, 10)}.pdf`,
                );
                if (name && name.trim()) {
                  onMergePdfs(
                    pdfDocs.map((d) => d.id),
                    name.trim(),
                  );
                }
              }}
            >
              <FilePlus2 size={14} />
              <span>{pdfDocs.length} PDFs zu einer PDF zusammenfügen</span>
            </button>
          )}

          <div className="batch-tool-grid">
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              disabled={isBusy}
              onClick={(e) => onShareDocuments(docIds, e.currentTarget)}
              title="Alle ausgewählten Dateien zusammen über AirDrop, Mail, WhatsApp usw. teilen"
            >
              <Share size={14} />
              <span>Teilen ({selectedDocuments.length})</span>
            </button>

            <button
              type="button"
              className="btn btn-secondary btn-sm"
              disabled={isBusy}
              onClick={() =>
                onExportTaxBundle(
                  docIds,
                  `Steuerpaket_${new Date().toISOString().slice(0, 10)}.zip`,
                )
              }
              title="Ausgewählte Belege + Excel/DATEV-Steuer_Summenliste.csv als ZIP exportieren"
            >
              <FileSpreadsheet size={14} />
              <span>Steuer-CSV</span>
            </button>

            <button
              type="button"
              className="btn btn-secondary btn-sm"
              disabled={isBusy}
              onClick={() =>
                onExportBatchZip(
                  docIds,
                  `DocVault_Auswahl_${new Date().toISOString().slice(0, 10)}.zip`,
                )
              }
              title="Ausgewählte Dokumente als ZIP-Archiv speichern"
            >
              <Archive size={14} />
              <span>Als ZIP</span>
            </button>
          </div>

          {allTags.length > 0 && (
            <div className="inline-control">
              <select
                className="select-input"
                value={selectedTagId}
                onChange={(e) => setSelectedTagId(e.target.value)}
              >
                <option value="">Tag für alle wählen…</option>
                {allTags.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                disabled={isBusy || !selectedTagId}
                onClick={() => {
                  if (selectedTagId) {
                    onAddTagToBatch(docIds, Number(selectedTagId));
                    setSelectedTagId("");
                  }
                }}
              >
                <TagIcon size={13} />
                <span>Taggen</span>
              </button>
            </div>
          )}

          <div className="inline-control">
            <select
              className="select-input"
              value={bulkMoveTarget}
              onChange={(e) => setBulkMoveTarget(e.target.value)}
            >
              <option value="inbox">Posteingang (_inbox)</option>
              {flatFolders.map((f) => (
                <option key={f.id} value={f.id}>
                  /{f.relativePath}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              disabled={isBusy}
              onClick={() =>
                onMoveBatchToFolder(
                  docIds,
                  bulkMoveTarget === "inbox" ? null : Number(bulkMoveTarget),
                )
              }
            >
              <FolderInput size={14} />
              <span>Alle verschieben</span>
            </button>
          </div>

          <div className="danger-zone">
            <button
              type="button"
              className="btn btn-danger-outline btn-sm"
              disabled={isBusy}
              onClick={() => onDeleteBatch(docIds)}
            >
              <Trash2 size={14} />
              <span>{selectedDocuments.length} in den Papierkorb</span>
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
};
