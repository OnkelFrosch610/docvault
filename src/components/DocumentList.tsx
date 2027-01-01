import React, { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  Archive,
  BookmarkPlus,
  BookOpen,
  Building2,
  Calendar,
  CalendarClock,
  Camera,
  Check,
  CheckCircle2,
  CheckSquare,
  Edit3,
  FileSignature,
  FileSpreadsheet,
  FileText,
  Filter,
  Folder as FolderIcon,
  GripVertical,
  Hash,
  Lock,
  Mail,
  Receipt,
  RotateCcw,
  Search,
  Sparkles,
  Square,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { ALLOWED_EXTENSIONS, formatAsn, formatBytes, formatEuro } from "../api";
import type {
  ActiveView,
  DocumentStatus,
  DocumentSummary,
  FolderTreeNode,
  HybridSearchResultItem,
  SearchResultItem,
  SmartFolder,
  SmartFolderFilter,
  Tag,
} from "../types";

interface DocumentListProps {
  activeView: ActiveView;
  activeFolder: FolderTreeNode | null;
  activeTag: Tag | null;
  activeSmartFolder: SmartFolder | null;
  documents: DocumentSummary[];
  searchResults: SearchResultItem[] | null;
  hybridResults: HybridSearchResultItem[] | null;
  hybridSearchEnabled: boolean;
  searchQuery: string;
  searchEverywhere: boolean;
  statusFilter: DocumentStatus | "all";
  dateFrom: string;
  dateTo: string;
  senderFilter: string;
  selectedDocumentIds: number[];
  isExternalDragOver: boolean;
  isClassifying: boolean;
  isLoading: boolean;
  inboxCount: number;
  onSearchChange: (q: string) => void;
  onToggleHybridSearch: () => void;
  onToggleSearchEverywhere: () => void;
  onStatusFilterChange: (filter: DocumentStatus | "all") => void;
  onDateFromChange: (v: string) => void;
  onDateToChange: (v: string) => void;
  onSenderFilterChange: (v: string) => void;
  onResetExtraFilters: () => void;
  onSaveSmartFolder: (name: string, filter: SmartFolderFilter) => Promise<void>;
  onExportVisibleZip: (documentIds: number[], suggestedName: string) => void;
  onExportTaxBundle: (documentIds: number[], suggestedName: string) => void;
  onSelectSingleDocument: (id: number) => void;
  onToggleDocumentSelection: (id: number) => void;
  onSelectDocumentRange: (targetId: number, visibleIds: number[]) => void;
  onSetSelectedDocumentIds: (ids: number[]) => void;
  onOpenDocument: (documentId: number, fileName: string) => void;
  onImportViaDialog: () => void;
  onImportPhotosAsPdf: () => void;
  onImportFromAppleMail: () => void;
  onImportViaBrowserFiles: (files: FileList) => void;
  onClassifyInbox: () => void;
  onClassifySelected: (ids: number[]) => void;
  onQuickSortSelectedSuggestions: () => void;
  onEditActiveFolder: (folder: FolderTreeNode) => void;
  onRestoreDocument: (documentId: number) => void;
  onRestoreDocumentsBatch: (documentIds: number[]) => void;
  onPurgeDocument: (documentId: number) => void;
  onEmptyTrash: () => void;
}

const STATUS_LABELS: Record<DocumentStatus, string> = {
  inbox: "Inbox",
  suggested: "Vorschlag",
  filed: "Einsortiert",
};

interface MarqueeRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

function renderHighlightedSnippet(snippet: string): React.ReactNode {
  const parts = snippet.split(/(\[\[.*?\]\])/g);
  return parts.map((part, idx) => {
    if (part.startsWith("[[") && part.endsWith("]]")) {
      return (
        <mark key={idx} className="fts-mark">
          {part.slice(2, -2)}
        </mark>
      );
    }
    return <React.Fragment key={idx}>{part}</React.Fragment>;
  });
}

function getFileExtension(fileName: string): string {
  const dot = fileName.lastIndexOf(".");
  return dot >= 0 ? fileName.slice(dot + 1).toUpperCase() : "DOK";
}

export const DocumentList: React.FC<DocumentListProps> = ({
  activeView,
  activeFolder,
  activeTag,
  activeSmartFolder,
  documents,
  searchResults,
  hybridResults,
  hybridSearchEnabled,
  searchQuery,
  searchEverywhere,
  statusFilter,
  dateFrom,
  dateTo,
  senderFilter,
  selectedDocumentIds,
  isExternalDragOver,
  isClassifying,
  isLoading,
  inboxCount,
  onSearchChange,
  onToggleHybridSearch,
  onToggleSearchEverywhere,
  onStatusFilterChange,
  onDateFromChange,
  onDateToChange,
  onSenderFilterChange,
  onResetExtraFilters,
  onSaveSmartFolder,
  onExportVisibleZip,
  onExportTaxBundle,
  onSelectSingleDocument,
  onToggleDocumentSelection,
  onSelectDocumentRange,
  onSetSelectedDocumentIds,
  onOpenDocument,
  onImportViaDialog,
  onImportPhotosAsPdf,
  onImportFromAppleMail,
  onImportViaBrowserFiles,
  onClassifyInbox,
  onClassifySelected,
  onQuickSortSelectedSuggestions,
  onEditActiveFolder,
  onRestoreDocument,
  onRestoreDocumentsBatch,
  onPurgeDocument,
  onEmptyTrash,
}) => {
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const listContainerRef = useRef<HTMLDivElement | null>(null);
  const rowElementsRef = useRef<Map<number, HTMLDivElement>>(new Map());
  const justFinishedMarqueeRef = useRef(false);

  const [marqueeRect, setMarqueeRect] = useState<MarqueeRect | null>(null);
  const [showFilters, setShowFilters] = useState(false);

  const isTrashView = activeView.kind === "trash";
  const isSmartView = activeView.kind === "smart";

  const selectedSet = new Set(selectedDocumentIds);
  const hasExtraFilters =
    dateFrom.trim().length > 0 ||
    dateTo.trim().length > 0 ||
    senderFilter.trim().length > 0;

  const viewTitle =
    activeView.kind === "inbox"
      ? "Posteingang & Prüfung"
      : activeView.kind === "due"
        ? "Anstehende Fristen"
        : activeView.kind === "all"
          ? "Alle Dokumente"
          : activeView.kind === "trash"
            ? "Papierkorb"
            : activeView.kind === "smart"
              ? activeSmartFolder?.name ?? "Gespeicherte Ansicht"
              : activeView.kind === "tag"
                ? `Tag: ${activeTag?.name ?? "Tag"}`
                : activeFolder?.name ?? "Ordner";

  const todayIso = new Date().toISOString().slice(0, 10);

  const isSearching = !isTrashView && !isSmartView && searchQuery.trim().length > 0;
  const rows: Array<{
    doc: DocumentSummary;
    snippet?: string;
    similarity?: number;
    matchMode?: string;
  }> = isSearching
    ? hybridSearchEnabled && hybridResults
      ? hybridResults.map((item) => ({
          doc: item.document,
          snippet: item.snippet,
          similarity: item.similarity,
          matchMode: item.match_mode,
        }))
      : (searchResults ?? []).map((item) => ({
          doc: item.document,
          snippet: item.snippet,
        }))
    : documents.map((doc) => ({ doc }));

  const handleSaveCurrentView = async () => {
    const defaultName =
      senderFilter.trim() ||
      searchQuery.trim() ||
      (activeTag ? `Tag ${activeTag.name}` : "Meine Ansicht");
    const name = window.prompt("Name für die gespeicherte Ansicht (Smart Folder):", defaultName);
    if (!name || !name.trim()) return;
    const filter: SmartFolderFilter = {
      query: searchQuery.trim() || null,
      status: statusFilter === "all" ? null : statusFilter,
      tag_id: activeView.kind === "tag" ? activeView.tagId : null,
      has_due_date: activeView.kind === "due",
      date_from: dateFrom.trim() || null,
      date_to: dateTo.trim() || null,
      sender: senderFilter.trim() || null,
    };
    await onSaveSmartFolder(name.trim(), filter);
  };

  const visibleIds = rows.map((r) => r.doc.id);

  const selectedDocsWithReadySuggestion = rows.filter(
    ({ doc }) =>
      selectedSet.has(doc.id) &&
      doc.pending_suggestion !== null &&
      doc.pending_suggestion.suggested_folder_id !== null,
  ).length;

  // Cleanup marquee body class on unmount
  useEffect(() => {
    return () => {
      document.body.classList.remove("selecting-marquee");
    };
  }, []);

  const handleListMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;

    const target = e.target as HTMLElement | null;
    if (target?.closest('[data-no-marquee="true"], button, input, select, a')) {
      return;
    }

    const container = listContainerRef.current;
    if (!container || rows.length === 0) return;

    const containerRect = container.getBoundingClientRect();
    const startClientX = e.clientX;
    const startClientY = e.clientY;
    const startContentX = e.clientX - containerRect.left + container.scrollLeft;
    const startContentY = e.clientY - containerRect.top + container.scrollTop;
    const additive = e.metaKey || e.ctrlKey;
    const baseSelection = new Set(selectedDocumentIds);

    let active = false;

    const updateMarquee = (clientX: number, clientY: number) => {
      const rectNow = container.getBoundingClientRect();

      // Gentle auto-scroll when dragging near top or bottom edges
      const edgeZone = 32;
      if (clientY < rectNow.top + edgeZone) {
        container.scrollTop -= 12;
      } else if (clientY > rectNow.bottom - edgeZone) {
        container.scrollTop += 12;
      }

      const curContentX = Math.max(
        0,
        Math.min(
          container.scrollWidth,
          clientX - rectNow.left + container.scrollLeft,
        ),
      );
      const curContentY = Math.max(
        0,
        Math.min(
          container.scrollHeight,
          clientY - rectNow.top + container.scrollTop,
        ),
      );

      const left = Math.min(startContentX, curContentX);
      const top = Math.min(startContentY, curContentY);
      const width = Math.abs(curContentX - startContentX);
      const height = Math.abs(curContentY - startContentY);

      setMarqueeRect({ left, top, width, height });

      // Convert marquee box back to viewport coordinates for exact intersection testing
      const vpLeft = rectNow.left + left - container.scrollLeft;
      const vpTop = rectNow.top + top - container.scrollTop;
      const vpRight = vpLeft + width;
      const vpBottom = vpTop + height;

      const hitIds: number[] = [];
      for (const id of visibleIds) {
        const el = rowElementsRef.current.get(id);
        if (!el) continue;
        const r = el.getBoundingClientRect();
        const intersects =
          r.right >= vpLeft &&
          r.left <= vpRight &&
          r.bottom >= vpTop &&
          r.top <= vpBottom;
        if (intersects) {
          hitIds.push(id);
        }
      }

      if (additive) {
        const merged = new Set(baseSelection);
        for (const id of hitIds) merged.add(id);
        onSetSelectedDocumentIds(
          visibleIds.filter((id) => merged.has(id)),
        );
      } else {
        onSetSelectedDocumentIds(hitIds);
      }
    };

    const handleMouseMove = (moveEvt: MouseEvent) => {
      if (!active) {
        const dist = Math.hypot(
          moveEvt.clientX - startClientX,
          moveEvt.clientY - startClientY,
        );
        if (dist < 6) return;
        active = true;
        document.body.classList.add("selecting-marquee");
      }
      moveEvt.preventDefault();
      updateMarquee(moveEvt.clientX, moveEvt.clientY);
    };

    const handleMouseUp = () => {
      window.removeEventListener("mousemove", handleMouseMove);
      window.removeEventListener("mouseup", handleMouseUp);
      if (active) {
        document.body.classList.remove("selecting-marquee");
        setMarqueeRect(null);
        justFinishedMarqueeRef.current = true;
        setTimeout(() => {
          justFinishedMarqueeRef.current = false;
        }, 0);
      }
    };

    window.addEventListener("mousemove", handleMouseMove);
    window.addEventListener("mouseup", handleMouseUp);
  };

  const handleRowClick = (docId: number, e: React.MouseEvent) => {
    if (justFinishedMarqueeRef.current) return;

    if (e.shiftKey) {
      e.preventDefault();
      onSelectDocumentRange(docId, visibleIds);
    } else if (e.metaKey || e.ctrlKey) {
      e.preventDefault();
      onToggleDocumentSelection(docId);
    } else {
      onSelectSingleDocument(docId);
    }
  };

  const handleDragHandleStart = (docId: number, e: React.DragEvent) => {
    const idsToMove = selectedSet.has(docId) ? selectedDocumentIds : [docId];
    e.dataTransfer.setData("application/x-docvault-doc-ids", JSON.stringify(idsToMove));
    e.dataTransfer.setData("application/x-docvault-doc-id", String(docId));
    e.dataTransfer.effectAllowed = "move";
  };

  const allVisibleSelected =
    visibleIds.length > 0 && visibleIds.every((id) => selectedSet.has(id));

  return (
    <section className="pane pane-middle">
      <div className="middle-header">
        <div className="middle-header-top">
          <div className="middle-title-group">
            <h2>{viewTitle}</h2>
            {activeFolder && (
              <span className="path-breadcrumb">{activeFolder.relativePath}</span>
            )}
          </div>

          <div className="middle-header-actions">
            {isTrashView ? (
              rows.length > 0 && (
                <button
                  type="button"
                  className="btn btn-danger-outline btn-sm"
                  onClick={onEmptyTrash}
                >
                  <Trash2 size={14} />
                  <span>Papierkorb leeren ({rows.length})</span>
                </button>
              )
            ) : (
              <>
                {inboxCount > 0 && selectedDocumentIds.length < 2 && (
                  <button
                    type="button"
                    className="btn btn-accent btn-sm"
                    onClick={onClassifyInbox}
                    disabled={isClassifying}
                    title="Alle Dokumente mit Status 'Inbox' lokal analysieren"
                  >
                    <Sparkles size={14} />
                    <span>
                      {isClassifying ? "Analysiere..." : `KI-Prüfung (${inboxCount})`}
                    </span>
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={onImportFromAppleMail}
                  title="Markierte E-Mails oder ein Apple-Mail-Postfach (.eml + PDF-Anhänge) 100 % lokal importieren"
                >
                  <Mail size={14} />
                  <span>Mail</span>
                </button>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={onImportPhotosAsPdf}
                  title="Kassenbon oder Beleg-Foto (.jpg/.png/.heic) als PDF importieren & per Vision auslesen"
                >
                  <Camera size={14} />
                  <span>Beleg-Foto</span>
                </button>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  onClick={onImportViaDialog}
                >
                  <Upload size={14} />
                  <span>Importieren</span>
                </button>
              </>
            )}
          </div>
        </div>

        {isTrashView && (
          <div className="trash-info-banner">
            <Trash2 size={14} />
            <span>
              Gelöschte Dokumente liegen geschützt im lokalen Papierkorb (<code>_trash</code>) und können jederzeit wiederhergestellt oder endgültig entfernt werden.
            </span>
          </div>
        )}

        {activeFolder && (
          <div className="folder-desc-bar">
            <Sparkles size={13} className="muted-icon" />
            <span className="folder-desc-text">
              {activeFolder.description
                ? activeFolder.description
                : "Noch keine KI-Beschreibung hinterlegt — Stichwörter helfen bei der Zuordnung."}
            </span>
            <button
              type="button"
              className="link-btn"
              onClick={() => onEditActiveFolder(activeFolder)}
            >
              <Edit3 size={12} />
              Bearbeiten
            </button>
          </div>
        )}

        {/* FTS5 Search Bar + Filter Toggle (hidden in Trash & Smart Folder views) */}
        {!isTrashView && !isSmartView && (
          <>
            <div className="search-row">
              <div className="search-input-wrap">
                <Search size={15} className="search-icon" />
                <input
                  type="text"
                  className="search-input"
                  value={searchQuery}
                  onChange={(e) => onSearchChange(e.target.value)}
                  placeholder={
                    hybridSearchEnabled
                      ? "Hybrid-Suche (Sinn + Volltext + ASN-0001)…"
                      : "Volltextsuche (FTS5) oder ASN-0001 in Dateiname, Absender & Inhalt..."
                  }
                />
                {searchQuery && (
                  <button
                    type="button"
                    className="search-clear"
                    onClick={() => onSearchChange("")}
                    aria-label="Suche leeren"
                  >
                    <X size={14} />
                  </button>
                )}
              </div>
              <button
                type="button"
                className={`scope-toggle ${hybridSearchEnabled ? "active" : ""}`}
                onClick={onToggleHybridSearch}
                title="Hybrid-Suche (FTS5 + lokale Embeddings) — findet Dokumente auch nach Bedeutung, nicht nur nach exakten Wörtern"
              >
                <Sparkles size={13} />
                <span>Hybrid</span>
              </button>
              <button
                type="button"
                className={`scope-toggle ${showFilters || hasExtraFilters ? "active" : ""}`}
                onClick={() => setShowFilters((v) => !v)}
                title="Nach Zeitraum & Absender filtern, als Ansicht speichern oder als ZIP exportieren"
              >
                <Filter size={13} />
                <span>Filter</span>
              </button>
              {activeView.kind !== "all" && isSearching && (
                <button
                  type="button"
                  className={`scope-toggle ${searchEverywhere ? "active" : ""}`}
                  onClick={onToggleSearchEverywhere}
                  title="Zwischen aktuellem Ordner und gesamtem Tresor umschalten"
                >
                  {searchEverywhere ? "Gesamter Tresor" : "Nur diese Ansicht"}
                </button>
              )}
            </div>

            {/* Collapsible Date / Sender Filter, Save Smart Folder & Tax ZIP Export Bar */}
            {(showFilters || hasExtraFilters) && (
              <div className="advanced-filter-bar">
                <label className="adv-filter-field">
                  <span>Von</span>
                  <input
                    type="date"
                    className="text-input filter-input-sm"
                    value={dateFrom}
                    onChange={(e) => onDateFromChange(e.target.value)}
                  />
                </label>
                <label className="adv-filter-field">
                  <span>Bis</span>
                  <input
                    type="date"
                    className="text-input filter-input-sm"
                    value={dateTo}
                    onChange={(e) => onDateToChange(e.target.value)}
                  />
                </label>
                <label className="adv-filter-field adv-filter-grow">
                  <span>Absender</span>
                  <input
                    type="text"
                    className="text-input filter-input-sm"
                    value={senderFilter}
                    onChange={(e) => onSenderFilterChange(e.target.value)}
                    placeholder="z. B. Finanzamt, Stadtwerke"
                  />
                </label>
                {hasExtraFilters && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-xs"
                    onClick={onResetExtraFilters}
                    title="Filter zurücksetzen"
                  >
                    Zurücksetzen
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-secondary btn-xs"
                  onClick={handleSaveCurrentView}
                  title="Aktuelle Filter & Suche als Smart Folder in der Seitenleiste speichern"
                >
                  <BookmarkPlus size={13} />
                  <span>Ansicht speichern</span>
                </button>
                {visibleIds.length > 0 && (
                  <>
                    <button
                      type="button"
                      className="btn btn-secondary btn-xs"
                      onClick={() =>
                        onExportTaxBundle(
                          visibleIds,
                          `Steuerpaket_${viewTitle.replace(/[^a-zA-Z0-9äöüÄÖÜß_-]/g, "_")}.zip`,
                        )
                      }
                      title="Belege + Excel/DATEV-kompatible Steuer_Summenliste.csv als ZIP exportieren"
                    >
                      <FileSpreadsheet size={13} />
                      <span>Steuer-CSV ({visibleIds.length})</span>
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-xs"
                      onClick={() =>
                        onExportVisibleZip(
                          visibleIds,
                          `${viewTitle.replace(/[^a-zA-Z0-9äöüÄÖÜß_-]/g, "_")}_Export.zip`,
                        )
                      }
                      title="Nur Originaldateien als ZIP-Archiv exportieren"
                    >
                      <Archive size={13} />
                      <span>ZIP</span>
                    </button>
                  </>
                )}
              </div>
            )}

            {/* Status Filter Pills */}
            <div className="filter-pills">
              {(["all", "inbox", "suggested", "filed"] as const).map((status) => (
                <button
                  key={status}
                  type="button"
                  className={`filter-pill ${statusFilter === status ? "active" : ""}`}
                  onClick={() => onStatusFilterChange(status)}
                >
                  {status === "all" ? "Alle" : STATUS_LABELS[status]}
                </button>
              ))}
              <span className="result-counter">
                {rows.length} {rows.length === 1 ? "Dokument" : "Dokumente"}
              </span>
            </div>
          </>
        )}

        {(isTrashView || isSmartView) && (
          <div className="filter-pills">
            {isSmartView && visibleIds.length > 0 && (
              <button
                type="button"
                className="btn btn-secondary btn-xs"
                onClick={() =>
                  onExportTaxBundle(
                    visibleIds,
                    `Steuerpaket_${viewTitle.replace(/[^a-zA-Z0-9äöüÄÖÜß_-]/g, "_")}.zip`,
                  )
                }
                title="Alle Dokumente dieser Ansicht + Steuer_Summenliste.csv als ZIP exportieren"
              >
                <FileSpreadsheet size={12} />
                <span>Steuer-ZIP + CSV ({visibleIds.length})</span>
              </button>
            )}
            <span className="result-counter">
              {rows.length} {rows.length === 1 ? "Dokument" : "Dokumente"}
            </span>
          </div>
        )}
      </div>

      {/* Multi-Select Context Action Bar */}
      {selectedDocumentIds.length >= 2 ? (
        <div className="selection-toolbar">
          <div className="selection-toolbar-left">
            <strong className="selection-count-label">
              {selectedDocumentIds.length} ausgewählt
            </strong>
            <button
              type="button"
              className="link-btn"
              onClick={() =>
                allVisibleSelected
                  ? onSetSelectedDocumentIds([])
                  : onSetSelectedDocumentIds(visibleIds)
              }
            >
              {allVisibleSelected ? "Keine" : `Alle (${visibleIds.length})`}
            </button>
            <button
              type="button"
              className="link-btn muted-link"
              onClick={() => onSetSelectedDocumentIds([])}
            >
              Aufheben
            </button>
          </div>

          <div className="selection-toolbar-actions">
            {isTrashView ? (
              <button
                type="button"
                className="btn btn-success btn-xs"
                onClick={() => onRestoreDocumentsBatch(selectedDocumentIds)}
              >
                <RotateCcw size={13} />
                <span>Wiederherstellen ({selectedDocumentIds.length})</span>
              </button>
            ) : (
              <>
                <button
                  type="button"
                  className="btn btn-accent btn-xs"
                  disabled={isClassifying}
                  onClick={() => onClassifySelected(selectedDocumentIds)}
                >
                  <Sparkles size={13} />
                  <span>
                    {isClassifying
                      ? "Analysiere..."
                      : `Analysieren (${selectedDocumentIds.length})`}
                  </span>
                </button>

                {selectedDocsWithReadySuggestion > 0 && (
                  <button
                    type="button"
                    className="btn btn-success btn-xs"
                    disabled={isClassifying}
                    onClick={onQuickSortSelectedSuggestions}
                  >
                    <Check size={13} />
                    <span>Einsortieren ({selectedDocsWithReadySuggestion})</span>
                  </button>
                )}
              </>
            )}
          </div>
        </div>
      ) : !isTrashView ? (
        /* Drag & Drop / Dialog Import Zone */
        <div
          className={`dropzone ${isExternalDragOver ? "drag-active" : ""}`}
          onClick={onImportViaDialog}
          onDragOver={(e) => {
            if (e.dataTransfer.types.includes("Files")) {
              e.preventDefault();
            }
          }}
          onDrop={(e) => {
            if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
              e.preventDefault();
              onImportViaBrowserFiles(e.dataTransfer.files);
            }
          }}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              onImportViaDialog();
            }
          }}
        >
          <input
            ref={fileInputRef}
            type="file"
            multiple
            hidden
            accept={ALLOWED_EXTENSIONS.map((e) => `.${e}`).join(",")}
            onChange={(e) => {
              if (e.target.files && e.target.files.length > 0) {
                onImportViaBrowserFiles(e.target.files);
                e.target.value = "";
              }
            }}
          />
          <Upload size={16} />
          <div className="dropzone-copy">
            <strong>
              {isExternalDragOver
                ? "Loslassen zum lokalen Importieren"
                : activeFolder
                  ? `Dateien hier ablegen -> ${activeFolder.name}`
                  : "Dateien per Drag & Drop in den Posteingang ziehen oder klicken"}
            </strong>
            <span>
              .pdf (inkl. macOS OCR), .docx, .odt, .eml (E-Mail + Anhänge), .txt, .md, .csv, .xlsx · Mehrfachauswahl per Rahmen, ⌘- oder ⇧-Klick
            </span>
          </div>
        </div>
      ) : null}

      {/* Document Rows with Marquee Rubber-Band Selection */}
      <div
        ref={listContainerRef}
        className={`doc-list-scroll ${selectedDocumentIds.length > 0 ? "has-selection" : ""}`}
        onMouseDown={handleListMouseDown}
      >
        {marqueeRect && (
          <div
            className="marquee-box"
            style={{
              left: `${marqueeRect.left}px`,
              top: `${marqueeRect.top}px`,
              width: `${marqueeRect.width}px`,
              height: `${marqueeRect.height}px`,
            }}
          />
        )}

        {isLoading ? (
          <div className="empty-list">Lade Dokumente...</div>
        ) : rows.length === 0 ? (
          <div className="empty-list">
            {isTrashView ? (
              <Trash2 size={30} className="muted-icon" />
            ) : (
              <FileText size={30} className="muted-icon" />
            )}
            <h3>
              {isTrashView
                ? "Der Papierkorb ist leer"
                : isSearching
                  ? "Keine Treffer in der Volltextsuche"
                  : "Keine Dokumente in dieser Ansicht"}
            </h3>
            <p>
              {isTrashView
                ? "Gelöschte Dokumente erscheinen hier zuerst sicher, bevor sie endgültig entfernt werden."
                : isSearching
                  ? "Versuche einen anderen Suchbegriff oder erweitere den Suchbereich auf den gesamten Tresor."
                  : isSmartView
                    ? "Aktuell erfüllt kein Dokument die Filterkriterien dieser gespeicherten Ansicht."
                    : "Ziehe PDF-, Office- oder Textdateien in die Import-Zone oben oder klicke auf 'Importieren'."}
            </p>
          </div>
        ) : (
          rows.map(({ doc, snippet, similarity, matchMode }) => {
            const ext = getFileExtension(doc.file_name);
            const isSelected = selectedSet.has(doc.id);
            const isSpreadsheet = ext === "XLSX" || ext === "CSV";
            const asnLabel = formatAsn(doc.asn);
            const euroLabel = formatEuro(doc.invoice_amount, doc.invoice_currency ?? "EUR");
            const showActionBadge =
              Boolean(doc.action_item) &&
              doc.action_type !== null &&
              doc.action_type !== "archive";

            return (
              <div
                key={doc.id}
                ref={(el) => {
                  if (el) {
                    rowElementsRef.current.set(doc.id, el);
                  } else {
                    rowElementsRef.current.delete(doc.id);
                  }
                }}
                data-doc-id={doc.id}
                className={`doc-row ${isSelected ? "selected" : ""}`}
                onClick={(e) => handleRowClick(doc.id, e)}
                onDoubleClick={() => {
                  if (!isTrashView) onOpenDocument(doc.id, doc.file_name);
                }}
              >
                <button
                  type="button"
                  data-no-marquee="true"
                  className={`doc-checkbox ${isSelected ? "checked" : ""}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onToggleDocumentSelection(doc.id);
                  }}
                  title={isSelected ? "Auswahl entfernen" : "Zur Auswahl hinzufügen"}
                  aria-label={isSelected ? "Auswahl entfernen" : "Auswählen"}
                >
                  {isSelected ? <CheckSquare size={15} /> : <Square size={15} />}
                </button>

                <div className={`doc-ext-badge ext-${ext.toLowerCase()}`}>
                  {isSpreadsheet ? <FileSpreadsheet size={15} /> : <FileText size={15} />}
                  <span>{ext}</span>
                </div>

                <div className="doc-row-body">
                  <div className="doc-row-top">
                    {doc.is_encrypted && (
                      <span
                        className="secret-doc-lock"
                        title="AES-256-GCM verschlüsselt auf der Festplatte"
                      >
                        <Lock size={12} />
                      </span>
                    )}
                    <span className="doc-name" title={doc.file_name}>
                      {doc.file_name}
                    </span>
                    {asnLabel && (
                      <span className="asn-mini-pill" title="Archiv-Seriennummer">
                        <Hash size={10} />
                        {asnLabel.replace("ASN-", "")}
                      </span>
                    )}
                    <span className={`status-badge status-${doc.status}`}>
                      {STATUS_LABELS[doc.status]}
                    </span>
                  </div>

                  <div className="doc-meta-line">
                    {doc.sender && (
                      <span className="meta-chip">
                        <Building2 size={11} />
                        {doc.sender}
                      </span>
                    )}
                    {doc.doc_date && (
                      <span className="meta-chip">
                        <Calendar size={11} />
                        {doc.doc_date}
                      </span>
                    )}
                    {doc.folder_path && (
                      <span className="meta-chip">
                        <FolderIcon size={11} />
                        {doc.folder_path}
                      </span>
                    )}
                    <span className="meta-size">{formatBytes(doc.file_size)}</span>
                  </div>

                  {(showActionBadge ||
                    euroLabel ||
                    doc.is_contract ||
                    doc.due_date ||
                    doc.tags.length > 0 ||
                    (matchMode === "semantic" && similarity && similarity > 0)) && (
                    <div className="doc-badges-row">
                      {euroLabel && (
                        <span
                          className={`finance-chip payment-${doc.payment_status}`}
                          title={
                            doc.payment_status === "paid"
                              ? "Bezahlt"
                              : doc.payment_status === "unpaid"
                                ? "Offene Rechnung"
                                : "Erkannter Betrag"
                          }
                        >
                          {doc.payment_status === "paid" ? (
                            <CheckCircle2 size={11} />
                          ) : (
                            <Receipt size={11} />
                          )}
                          <span>{euroLabel}</span>
                        </span>
                      )}
                      {doc.is_contract && (
                        <span
                          className="contract-mini-chip"
                          title={
                            doc.cancel_by_date
                              ? `Vertrag · Kündigen bis ${doc.cancel_by_date}`
                              : "Vertrag"
                          }
                        >
                          <FileSignature size={11} />
                          <span>
                            {doc.cancel_by_date ? `Künd.: ${doc.cancel_by_date}` : "Vertrag"}
                          </span>
                        </span>
                      )}
                      {showActionBadge && (
                        <span
                          className={`action-badge action-${doc.action_type ?? "review"}`}
                          title="KI-Handlungsempfehlung"
                        >
                          <AlertCircle size={11} />
                          <span>{doc.action_item}</span>
                        </span>
                      )}
                      {matchMode && matchMode !== "fts5" && similarity && similarity > 0 && (
                        <span
                          className="sim-pill"
                          title="Semantische Ähnlichkeit (Hybrid Search)"
                        >
                          {matchMode === "hybrid" ? "Hybrid" : "Sinn"} ·{" "}
                          {Math.round(similarity * 100)} %
                        </span>
                      )}
                      {doc.due_date && (
                        <span
                          className={`due-chip ${
                            doc.due_date < todayIso ? "overdue" : "upcoming"
                          }`}
                        >
                          <CalendarClock size={11} />
                          <span>
                            {doc.due_label ? `${doc.due_label}: ` : "Frist: "}
                            {doc.due_date}
                          </span>
                        </span>
                      )}
                      {doc.tags.map((tag) => (
                        <span
                          key={tag.id}
                          className="tag-chip-mini"
                          style={{ borderColor: tag.color }}
                        >
                          <span
                            className="tag-color-dot"
                            style={{ backgroundColor: tag.color }}
                          />
                          {tag.name}
                        </span>
                      ))}
                    </div>
                  )}

                  {!isTrashView && doc.pending_suggestion && (
                    <div className="doc-suggestion-inline">
                      <Sparkles size={12} />
                      <span>
                        Vorschlag:{" "}
                        <strong>
                          {doc.pending_suggestion.suggested_folder_path ?? "Kein Ordner"}
                        </strong>{" "}
                        ({Math.round(doc.pending_suggestion.confidence * 100)} %)
                      </span>
                    </div>
                  )}

                  {snippet && (
                    <div className="doc-snippet">
                      {renderHighlightedSnippet(snippet)}
                    </div>
                  )}
                </div>

                <div className="doc-row-right-tools" data-no-marquee="true">
                  {isTrashView ? (
                    <>
                      <button
                        type="button"
                        className="doc-open-btn"
                        onClick={(e) => {
                          e.stopPropagation();
                          onRestoreDocument(doc.id);
                        }}
                        title="Dokument aus Papierkorb wiederherstellen"
                        aria-label="Wiederherstellen"
                      >
                        <RotateCcw size={14} />
                      </button>
                      <button
                        type="button"
                        className="doc-open-btn danger"
                        onClick={(e) => {
                          e.stopPropagation();
                          onPurgeDocument(doc.id);
                        }}
                        title="Endgültig von der Festplatte löschen"
                        aria-label="Endgültig löschen"
                      >
                        <Trash2 size={14} />
                      </button>
                    </>
                  ) : (
                    <>
                      <button
                        type="button"
                        className="doc-open-btn"
                        onClick={(e) => {
                          e.stopPropagation();
                          onOpenDocument(doc.id, doc.file_name);
                        }}
                        title="Dokument im Tab öffnen (Doppelklick)"
                        aria-label="Dokument öffnen"
                      >
                        <BookOpen size={14} />
                      </button>
                      <div
                        className="doc-drag-handle"
                        draggable
                        onDragStart={(e) => handleDragHandleStart(doc.id, e)}
                        onClick={(e) => e.stopPropagation()}
                        title={
                          isSelected && selectedDocumentIds.length > 1
                            ? `${selectedDocumentIds.length} ausgewählte Dokumente auf einen Ordner ziehen`
                            : "Dokument auf einen Ordner links ziehen"
                        }
                      >
                        <GripVertical size={14} />
                      </div>
                    </>
                  )}
                </div>
              </div>
            );
          })
        )}
      </div>
    </section>
  );
};
