import React, { useEffect, useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  BookOpen,
  CalendarClock,
  CalendarPlus,
  Check,
  CheckCircle2,
  Copy,
  Edit3,
  FileSignature,
  FileText,
  FolderInput,
  FolderOpen,
  HardDrive,
  Hash,
  Layers,
  Link2,
  MessageSquareText,
  Plus,
  Printer,
  QrCode,
  Receipt,
  RefreshCw,
  RotateCcw,
  Save,
  ScanEye,
  Send,
  Share,
  Sparkles,
  StickyNote,
  Tag as TagIcon,
  Trash2,
  Wand2,
  X,
  Zap,
} from "lucide-react";
import { api, FILE_MANAGER_LABEL, formatAsn, formatBytes, formatEuro } from "../api";
import type {
  DocumentDetail,
  DocumentQaResponse,
  DocumentStatus,
  DocumentSummary,
  FolderTreeNode,
  GiroCodePayload,
  SimilarDocumentHit,
  Tag,
} from "../types";

interface DocumentInspectorProps {
  document: DocumentDetail | null;
  flatFolders: FolderTreeNode[];
  allTags: Tag[];
  confidenceThreshold: number;
  isBusy: boolean;
  hideTextPreview?: boolean;
  onClose?: () => void;
  onOpenDocument?: (documentId: number, fileName: string) => void;
  onRenameDocument: (documentId: number, newName: string) => Promise<void>;
  onPrintDocument: (documentId: number, fileName: string) => void;
  onShareDocuments: (
    documentIds: number[],
    anchorEl: HTMLElement | null,
  ) => void;
  onRevealInFinder: (documentId: number) => void;
  onMarkActionDone: (documentId: number) => void;
  onExportDeadlineIcs: (documentId: number) => void;
  onAssignNextAsn: (documentId: number) => void;
  onSetDocumentAsn: (documentId: number, asn: number | null) => Promise<void>;
  onAddDocumentNote: (documentId: number, content: string) => Promise<void>;
  onDeleteDocumentNote: (documentId: number, noteId: number) => Promise<void>;
  onLinkDocuments: (
    sourceId: number,
    targetId: number,
    relationLabel: string,
  ) => Promise<void>;
  onUnlinkDocument: (documentId: number, linkId: number) => Promise<void>;
  onRestoreDocument: (documentId: number) => void;
  onPurgeDocument: (documentId: number) => void;
  onVisionAnalyze: (documentId: number) => Promise<void>;
  onSaveFinance: (params: {
    documentId: number;
    invoiceAmount: number | null;
    invoiceVatAmount: number | null;
    invoiceIban: string | null;
    invoiceBic: string | null;
    invoiceRecipient: string | null;
    invoiceReference: string | null;
    invoiceNumber: string | null;
    paymentStatus: "none" | "unpaid" | "paid";
  }) => Promise<void>;
  onSetPaymentStatus: (
    documentId: number,
    paymentStatus: "none" | "unpaid" | "paid",
  ) => void;
  onSaveContract: (params: {
    documentId: number;
    isContract: boolean;
    contractStart: string | null;
    contractEnd: string | null;
    noticePeriodDays: number | null;
    autoRenewalMonths: number | null;
    contractMonthlyCost: number | null;
  }) => Promise<void>;
  onCreateRuleFromDoc: (doc: DocumentDetail) => void;
  onClassifySingle: (documentId: number) => void;
  onAcceptSuggestion: (
    suggestionId: number,
    applyRename?: boolean,
    customFileName?: string | null,
  ) => void;
  onOverrideSuggestion: (
    suggestionId: number,
    folderId: number,
    applyRename?: boolean,
    customFileName?: string | null,
  ) => void;
  onIgnoreSuggestion: (suggestionId: number) => void;
  onMoveDocument: (documentId: number, targetFolderId: number | null) => void;
  onSaveMetadata: (
    documentId: number,
    docDate: string | null,
    dueDate: string | null,
    dueLabel: string | null,
    sender: string | null,
  ) => void;
  onUpdateDocumentTags: (documentId: number, tagIds: number[]) => void;
  onCreateAndAssignTag: (documentId: number, tagName: string) => Promise<void>;
  onReextractText: (documentId: number) => void;
  onDeleteDocument: (documentId: number) => void;
}

const STATUS_LABELS: Record<DocumentStatus, string> = {
  inbox: "Inbox",
  suggested: "Vorschlag",
  filed: "Einsortiert",
};

function splitFileName(fileName: string): { stem: string; ext: string } {
  const dot = fileName.lastIndexOf(".");
  if (dot <= 0) return { stem: fileName, ext: "" };
  return { stem: fileName.slice(0, dot), ext: fileName.slice(dot) };
}

export const DocumentInspector: React.FC<DocumentInspectorProps> = ({
  document,
  flatFolders,
  allTags,
  confidenceThreshold,
  isBusy,
  hideTextPreview = false,
  onClose,
  onOpenDocument,
  onRenameDocument,
  onPrintDocument,
  onShareDocuments,
  onRevealInFinder,
  onMarkActionDone,
  onExportDeadlineIcs,
  onAssignNextAsn,
  onSetDocumentAsn,
  onAddDocumentNote,
  onDeleteDocumentNote,
  onLinkDocuments,
  onUnlinkDocument,
  onRestoreDocument,
  onPurgeDocument,
  onVisionAnalyze,
  onSaveFinance,
  onSetPaymentStatus,
  onSaveContract,
  onCreateRuleFromDoc,
  onClassifySingle,
  onAcceptSuggestion,
  onOverrideSuggestion,
  onIgnoreSuggestion,
  onMoveDocument,
  onSaveMetadata,
  onUpdateDocumentTags,
  onCreateAndAssignTag,
  onReextractText,
  onDeleteDocument,
}) => {
  const [senderDraft, setSenderDraft] = useState("");
  const [dateDraft, setDateDraft] = useState("");
  const [dueDateDraft, setDueDateDraft] = useState("");
  const [dueLabelDraft, setDueLabelDraft] = useState("Zahlbar bis");
  const [newTagDraft, setNewTagDraft] = useState("");
  const [showOverridePicker, setShowOverridePicker] = useState(false);
  const [overrideFolderId, setOverrideFolderId] = useState<string>("");
  const [moveTargetId, setMoveTargetId] = useState<string>("inbox");
  const [copiedHash, setCopiedHash] = useState(false);

  // Inline manual rename state
  const [isRenaming, setIsRenaming] = useState(false);
  const [renameStemDraft, setRenameStemDraft] = useState("");
  const [isSuggestingName, setIsSuggestingName] = useState(false);

  // AI suggestion rename toggle + editable draft
  const [applySuggestedName, setApplySuggestedName] = useState(true);
  const [suggestedNameDraft, setSuggestedNameDraft] = useState("");

  // ASN inline editor state
  const [isEditingAsn, setIsEditingAsn] = useState(false);
  const [asnDraft, setAsnDraft] = useState("");

  // Notes & Cross-Reference Link Picker state
  const [noteDraft, setNoteDraft] = useState("");
  const [showLinkPicker, setShowLinkPicker] = useState(false);
  const [linkRelation, setLinkRelation] = useState("Verknüpft");
  const [linkSearch, setLinkSearch] = useState("");
  const [linkCandidates, setLinkCandidates] = useState<DocumentSummary[]>([]);

  // Paket 2: Finance / GiroCode (EPC-QR), Contract editor, Vision & Similar Docs
  const [editingFinance, setEditingFinance] = useState(false);
  const [finAmount, setFinAmount] = useState("");
  const [finVat, setFinVat] = useState("");
  const [finIban, setFinIban] = useState("");
  const [finBic, setFinBic] = useState("");
  const [finRecipient, setFinRecipient] = useState("");
  const [finRef, setFinRef] = useState("");
  const [finInvNo, setFinInvNo] = useState("");
  const [finStatus, setFinStatus] = useState<"none" | "unpaid" | "paid">("none");
  const [giroCode, setGiroCode] = useState<GiroCodePayload | null>(null);
  const [giroError, setGiroError] = useState<string | null>(null);

  const [editingContract, setEditingContract] = useState(false);
  const [cStart, setCStart] = useState("");
  const [cEnd, setCEnd] = useState("");
  const [cNoticeDays, setCNoticeDays] = useState("90");
  const [cRenewalMonths, setCRenewalMonths] = useState("12");
  const [cMonthlyCost, setCMonthlyCost] = useState("");

  const [visionLoading, setVisionLoading] = useState(false);
  const [similarDocs, setSimilarDocs] = useState<SimilarDocumentHit[]>([]);
  const [inspectorTab, setInspectorTab] = useState<"overview" | "finance" | "details">("overview");

  // Local Document Q&A & Summary (powered by Gemma 3 4B / Ollama)
  const [qaQuestion, setQaQuestion] = useState("");
  const [qaLoading, setQaLoading] = useState(false);
  const [qaResult, setQaResult] = useState<DocumentQaResponse | null>(null);
  const [qaError, setQaError] = useState<string | null>(null);

  useEffect(() => {
    if (!document) return;
    setSenderDraft(document.sender ?? "");
    setDateDraft(document.doc_date ?? "");
    setDueDateDraft(document.due_date ?? "");
    setDueLabelDraft(document.due_label ?? "Zahlbar bis");
    setNewTagDraft("");
    setMoveTargetId(document.folder_id !== null ? String(document.folder_id) : "inbox");
    setShowOverridePicker(false);
    setOverrideFolderId(flatFolders[0] ? String(flatFolders[0].id) : "");
    setIsRenaming(false);
    setIsEditingAsn(false);
    setAsnDraft(document.asn !== null ? String(document.asn) : "");
    setNoteDraft("");
    setShowLinkPicker(false);
    setLinkSearch("");
    setEditingFinance(false);
    setFinAmount(document.invoice_amount !== null ? String(document.invoice_amount) : "");
    setFinVat(document.invoice_vat_amount !== null ? String(document.invoice_vat_amount) : "");
    setFinIban(document.invoice_iban ?? "");
    setFinBic(document.invoice_bic ?? "");
    setFinRecipient(document.invoice_recipient ?? document.sender ?? "");
    setFinRef(document.invoice_reference ?? "");
    setFinInvNo(document.invoice_number ?? "");
    setFinStatus(document.payment_status);
    setGiroCode(null);
    setGiroError(null);
    setEditingContract(false);
    setCStart(document.contract_start ?? "");
    setCEnd(document.contract_end ?? "");
    setCNoticeDays(
      document.notice_period_days !== null ? String(document.notice_period_days) : "90",
    );
    setCRenewalMonths(
      document.auto_renewal_months !== null ? String(document.auto_renewal_months) : "12",
    );
    setCMonthlyCost(
      document.contract_monthly_cost !== null ? String(document.contract_monthly_cost) : "",
    );
    setQaQuestion("");
    setQaResult(null);
    setQaError(null);

    const sugName = document.latest_suggestion?.suggested_file_name ?? "";
    setSuggestedNameDraft(sugName);
    setApplySuggestedName(
      sugName.length > 0 && sugName.toLowerCase() !== document.file_name.toLowerCase(),
    );
  }, [document, flatFolders]);

  // Background lookup of semantically similar documents / possible follow-up versions
  useEffect(() => {
    if (!document || document.deleted_at) {
      setSimilarDocs([]);
      return;
    }
    let cancelled = false;
    api
      .findSimilarDocuments(document.id, 4)
      .then((hits) => {
        if (!cancelled) setSimilarDocs(hits);
      })
      .catch(() => {
        if (!cancelled) setSimilarDocs([]);
      });
    return () => {
      cancelled = true;
    };
  }, [document?.id, document?.updated_at, document?.deleted_at]);

  // Populate cross-reference candidates when link picker is open
  useEffect(() => {
    if (!showLinkPicker || !document) return;
    let cancelled = false;
    const linkedIds = new Set([
      document.id,
      ...document.linked_documents.map((l) => l.document_id),
    ]);
    const trimmed = linkSearch.trim();
    const timer = setTimeout(() => {
      const req =
        trimmed.length >= 2
          ? api
              .searchDocuments({ query: trimmed })
              .then((hits) => hits.map((h) => h.document))
          : api.listDocuments({});
      req
        .then((docs) => {
          if (!cancelled) {
            setLinkCandidates(
              docs.filter((d) => !linkedIds.has(d.id)).slice(0, 8),
            );
          }
        })
        .catch(() => {
          if (!cancelled) setLinkCandidates([]);
        });
    }, trimmed.length >= 2 ? 120 : 0);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [showLinkPicker, linkSearch, document]);

  if (!document) {
    return (
      <aside className="pane pane-right">
        <div className="inspector-empty">
          <FileText size={34} className="muted-icon" />
          <h3>Kein Dokument ausgewählt</h3>
          <p>
            Wähle links ein Dokument aus, um extrahierten Text, Metadaten und lokale
            KI-Zuordnungsvorschläge zu prüfen.
          </p>
        </div>
      </aside>
    );
  }

  const { stem: currentStem, ext: currentExt } = splitFileName(document.file_name);
  const suggestion = document.latest_suggestion;
  const hasPendingSuggestion = suggestion?.decision === "pending";
  const hasUsefulSuggestedName =
    hasPendingSuggestion &&
    Boolean(suggestion?.suggested_file_name) &&
    suggestion?.suggested_file_name?.toLowerCase() !== document.file_name.toLowerCase();

  const confidencePct = suggestion ? Math.round(suggestion.confidence * 100) : 0;
  const confidenceLevel =
    suggestion && suggestion.confidence >= confidenceThreshold
      ? "high"
      : suggestion && suggestion.confidence >= 0.45
        ? "medium"
        : "low";

  const metadataDirty =
    (senderDraft.trim() || "") !== (document.sender ?? "") ||
    (dateDraft.trim() || "") !== (document.doc_date ?? "") ||
    (dueDateDraft.trim() || "") !== (document.due_date ?? "") ||
    (dueDateDraft.trim() !== "" &&
      (dueLabelDraft.trim() || "Frist") !== (document.due_label ?? "Frist"));

  const assignedTagIds = new Set(document.tags.map((t) => t.id));

  const toggleTag = (tagId: number) => {
    const next = new Set(assignedTagIds);
    if (next.has(tagId)) next.delete(tagId);
    else next.add(tagId);
    onUpdateDocumentTags(document.id, Array.from(next));
  };

  const currentFolderSelectValue =
    document.folder_id !== null ? String(document.folder_id) : "inbox";
  const moveDirty = moveTargetId !== currentFolderSelectValue;

  const startRenaming = () => {
    setRenameStemDraft(currentStem);
    setIsRenaming(true);
  };

  const commitRename = async () => {
    const cleaned = renameStemDraft.trim();
    if (!cleaned || cleaned === currentStem) {
      setIsRenaming(false);
      return;
    }
    try {
      await onRenameDocument(document.id, `${cleaned}${currentExt}`);
      setIsRenaming(false);
    } catch {
      // Error toast shown by App
    }
  };

  const handleSuggestNameIntoInput = async () => {
    setIsSuggestingName(true);
    try {
      const suggested = await api.suggestDocumentFileName(document.id);
      if (suggested) {
        const { stem } = splitFileName(suggested);
        setRenameStemDraft(stem);
      }
    } finally {
      setIsSuggestingName(false);
    }
  };

  const handleAskDocument = async (promptText: string) => {
    if (!document) return;
    const trimmed = promptText.trim();
    if (!trimmed) return;
    setQaLoading(true);
    setQaError(null);
    try {
      const res = await api.askDocumentAi(document.id, trimmed);
      setQaResult(res);
    } catch (err) {
      setQaError(String(err));
    } finally {
      setQaLoading(false);
    }
  };

  const copyHash = () => {
    navigator.clipboard?.writeText(document.sha256);
    setCopiedHash(true);
    setTimeout(() => setCopiedHash(false), 1500);
  };

  return (
    <aside className="pane pane-right">
      <div className="inspector-scroll">
        {/* Document Header with Inline Rename */}
        <div className="inspector-header">
          {isRenaming ? (
            <div className="inline-rename-box">
              <div className="inline-rename-row">
                <input
                  type="text"
                  className="text-input rename-input"
                  value={renameStemDraft}
                  onChange={(e) => setRenameStemDraft(e.target.value)}
                  autoFocus
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      commitRename();
                    } else if (e.key === "Escape") {
                      e.preventDefault();
                      setIsRenaming(false);
                    }
                  }}
                />
                {currentExt && <span className="ext-lock-pill">{currentExt}</span>}
              </div>
              <div className="inline-rename-actions">
                <button
                  type="button"
                  className="btn btn-accent btn-xs"
                  disabled={isSuggestingName}
                  onClick={handleSuggestNameIntoInput}
                  title="Sinnvollen Dateinamen aus Datum, Absender & Inhalt vorschlagen"
                >
                  <Wand2 size={12} />
                  <span>{isSuggestingName ? "..." : "KI-Name vorschlagen"}</span>
                </button>
                <div className="inline-rename-right">
                  <button
                    type="button"
                    className="btn btn-ghost btn-xs"
                    onClick={() => setIsRenaming(false)}
                  >
                    Abbrechen
                  </button>
                  <button
                    type="button"
                    className="btn btn-primary btn-xs"
                    disabled={isBusy || !renameStemDraft.trim()}
                    onClick={commitRename}
                  >
                    <Check size={12} />
                    <span>Speichern</span>
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <div className="inspector-title-row">
              <div className="inspector-title-wrap">
                <h3 title={document.file_name}>{document.file_name}</h3>
                <button
                  type="button"
                  className="icon-btn-xs"
                  onClick={startRenaming}
                  title="Dokument umbenennen (direkt auf Festplatte & in Datenbank)"
                  aria-label="Dokument umbenennen"
                >
                  <Edit3 size={13} />
                </button>
              </div>
              <div className="inspector-title-right">
                <span className={`status-badge status-${document.status}`}>
                  {STATUS_LABELS[document.status]}
                </span>
                {onClose && (
                  <button
                    type="button"
                    className="icon-btn-xs"
                    onClick={onClose}
                    title="Seitenansicht schließen (Esc)"
                    aria-label="Details schließen"
                  >
                    <X size={14} />
                  </button>
                )}
              </div>
            </div>
          )}

          <div className="inspector-submeta">
            <span>{formatBytes(document.file_size)}</span>
            <span>·</span>
            <span>{document.folder_path ? document.folder_path : "Posteingang (_inbox)"}</span>
          </div>

          {onOpenDocument && (
            <button
              type="button"
              className="btn btn-primary btn-sm inspector-open-btn"
              onClick={() => onOpenDocument(document.id, document.file_name)}
            >
              <BookOpen size={14} />
              <span>Dokument im Tab öffnen</span>
            </button>
          )}

          {/* Native macOS Quick Actions: Print, Share (AirDrop/Mail/WhatsApp), Reveal in Finder */}
          {document.deleted_at ? (
            <div className="trash-inspector-banner">
              <div className="trash-inspector-text">
                <Trash2 size={14} />
                <span>Dieses Dokument liegt im Papierkorb.</span>
              </div>
              <div className="trash-inspector-actions">
                <button
                  type="button"
                  className="btn btn-success btn-xs"
                  disabled={isBusy}
                  onClick={() => onRestoreDocument(document.id)}
                >
                  <RotateCcw size={13} />
                  <span>Wiederherstellen</span>
                </button>
                <button
                  type="button"
                  className="btn btn-danger-outline btn-xs"
                  disabled={isBusy}
                  onClick={() => onPurgeDocument(document.id)}
                >
                  <Trash2 size={13} />
                  <span>Endgültig löschen</span>
                </button>
              </div>
            </div>
          ) : (
            <div className="quick-action-strip">
              <button
                type="button"
                className="btn btn-secondary btn-xs quick-action-btn"
                disabled={isBusy}
                onClick={() => onPrintDocument(document.id, document.file_name)}
                title="Dokument drucken (⌘P)"
              >
                <Printer size={13} />
                <span>Drucken</span>
              </button>
              <button
                type="button"
                className="btn btn-secondary btn-xs quick-action-btn"
                disabled={isBusy}
                onClick={(e) => onShareDocuments([document.id], e.currentTarget)}
                title="Über macOS teilen (AirDrop, Mail, WhatsApp, Nachrichten…)"
              >
                <Share size={13} />
                <span>Teilen</span>
              </button>
              <button
                type="button"
                className="btn btn-secondary btn-xs quick-action-btn"
                disabled={isBusy}
                onClick={() => onRevealInFinder(document.id)}
                title={`Echte Datei im ${FILE_MANAGER_LABEL} anzeigen`}
              >
                <FolderOpen size={13} />
                <span>{FILE_MANAGER_LABEL === "Finder" ? "Finder" : "Ordner"}</span>
              </button>
            </div>
          )}

          {/* Clean 3-Tab Segmented Switcher — eliminates vertical clutter! */}
          <div className="inspector-tabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={inspectorTab === "overview"}
              className={`inspector-tab-btn ${inspectorTab === "overview" ? "active" : ""}`}
              onClick={() => setInspectorTab("overview")}
            >
              <span>Übersicht & KI</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={inspectorTab === "finance"}
              className={`inspector-tab-btn ${inspectorTab === "finance" ? "active" : ""}`}
              onClick={() => setInspectorTab("finance")}
            >
              <span>Finanzen</span>
              {(document.invoice_amount !== null ||
                document.invoice_iban !== null ||
                document.is_contract) && <span className="inspector-tab-dot" />}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={inspectorTab === "details"}
              className={`inspector-tab-btn ${inspectorTab === "details" ? "active" : ""}`}
              onClick={() => setInspectorTab("details")}
            >
              <span>Details</span>
              {(document.notes.length > 0 ||
                document.linked_documents.length > 0 ||
                document.tags.length > 0) && <span className="inspector-tab-dot" />}
            </button>
          </div>
        </div>

        {/* TAB 1: Übersicht & KI */}
        {inspectorTab === "overview" && (
          <>
        {/* 3-Sentence AI Summary & Action Badge Card */}
        {(document.summary || document.action_item) && (
          <div className="summary-action-card">
            <div className="summary-action-header">
              <span
                className={`action-badge action-${document.action_type ?? "archive"}`}
              >
                {document.action_type === "archive" ? (
                  <CheckCircle2 size={12} />
                ) : (
                  <AlertCircle size={12} />
                )}
                <span>
                  {document.action_item ||
                    (document.action_type === "archive"
                      ? "Nur Ablage"
                      : "Prüfen")}
                </span>
              </span>
              {document.action_type &&
                document.action_type !== "archive" &&
                !document.deleted_at && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-xs"
                    disabled={isBusy}
                    onClick={() => onMarkActionDone(document.id)}
                    title="Handlungsbedarf als erledigt markieren"
                  >
                    <Check size={12} />
                    <span>Erledigt</span>
                  </button>
                )}
            </div>
            {document.summary && (
              <p className="summary-action-text">{document.summary}</p>
            )}
          </div>
        )}

        {/* AI Suggestion / Confidence Gate Card */}
        <div className={`ai-card ${hasPendingSuggestion ? "ai-card-pending" : ""}`}>
          <div className="ai-card-header">
            <div className="ai-card-title">
              <Sparkles size={15} />
              <span>Lokale KI-Zuordnung</span>
            </div>
            <div className="ai-card-header-btns">
              {document.file_name.toLowerCase().endsWith(".pdf") &&
                !document.deleted_at && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-xs"
                    disabled={isBusy || visionLoading}
                    onClick={async () => {
                      setVisionLoading(true);
                      try {
                        await onVisionAnalyze(document.id);
                      } finally {
                        setVisionLoading(false);
                      }
                    }}
                    title="PDF-Seiten visuell mit lokalem gemma3:4b Vision auslesen (ideal für Kassenbons, Tabellen & Scans)"
                  >
                    <ScanEye size={12} className={visionLoading ? "spin" : ""} />
                    <span>{visionLoading ? "Vision…" : "Vision"}</span>
                  </button>
                )}
              <button
                type="button"
                className="btn btn-ghost btn-xs"
                disabled={isBusy || visionLoading}
                onClick={() => onClassifySingle(document.id)}
                title="Dokument mit lokaler KI / Regel-Fallback erneut prüfen"
              >
                <RefreshCw size={12} className={isBusy ? "spin" : ""} />
                <span>{suggestion ? "Neu prüfen" : "Analysieren"}</span>
              </button>
            </div>
          </div>

          {suggestion ? (
            <div className="ai-card-body">
              <div className="ai-meta-badges">
                <span className="source-pill">
                  {suggestion.source === "ollama" ? "Ollama lokal" : "Regel-Fallback"}
                </span>
                <span className={`decision-pill decision-${suggestion.decision}`}>
                  {suggestion.decision === "pending"
                    ? "Wartet auf Prüfung"
                    : suggestion.decision === "accepted"
                      ? "Angenommen"
                      : suggestion.decision === "overridden"
                        ? "Manuell gewählt"
                        : "Ignoriert"}
                </span>
              </div>

              <div className="ai-target-box">
                <div className="ai-target-label">Vorgeschlagener Zielordner</div>
                <div className="ai-target-value">
                  {suggestion.suggested_folder_path ?? "Kein eindeutiger Ordner"}
                </div>
              </div>

              {hasUsefulSuggestedName && (
                <div className="ai-rename-suggest-box">
                  <label className="ai-rename-toggle">
                    <input
                      type="checkbox"
                      checked={applySuggestedName}
                      onChange={(e) => setApplySuggestedName(e.target.checked)}
                    />
                    <span>Beim Einsortieren auch sinnvoll umbenennen:</span>
                  </label>
                  {applySuggestedName && (
                    <input
                      type="text"
                      className="text-input rename-suggest-input"
                      value={suggestedNameDraft}
                      onChange={(e) => setSuggestedNameDraft(e.target.value)}
                    />
                  )}
                </div>
              )}

              <div className="confidence-row">
                <div className="confidence-labels">
                  <span>Konfidenz</span>
                  <strong className={`conf-text-${confidenceLevel}`}>
                    {confidencePct} %
                  </strong>
                </div>
                <div className="confidence-track">
                  <div
                    className={`confidence-fill conf-fill-${confidenceLevel}`}
                    style={{ width: `${confidencePct}%` }}
                  />
                </div>
              </div>

              <div className="ai-reasoning">
                <strong>Begründung:</strong> {suggestion.reasoning}
              </div>

              {(suggestion.sender ||
                suggestion.doc_date ||
                suggestion.suggested_due_date ||
                suggestion.suggested_tags.length > 0) && (
                <div className="ai-detected-fields">
                  {suggestion.sender && (
                    <span>
                      Absender: <strong>{suggestion.sender}</strong>
                    </span>
                  )}
                  {suggestion.doc_date && (
                    <span>
                      Datum: <strong>{suggestion.doc_date}</strong>
                    </span>
                  )}
                  {suggestion.suggested_due_date && (
                    <span>
                      <CalendarClock size={11} />{" "}
                      {suggestion.suggested_due_label ?? "Frist"}:{" "}
                      <strong>{suggestion.suggested_due_date}</strong>
                    </span>
                  )}
                  {suggestion.suggested_tags.length > 0 && (
                    <span>
                      <TagIcon size={11} /> Tags:{" "}
                      <strong>{suggestion.suggested_tags.join(", ")}</strong>
                    </span>
                  )}
                </div>
              )}

              {hasPendingSuggestion && (
                <div className="ai-actions">
                  <button
                    type="button"
                    className="btn btn-success btn-sm"
                    disabled={isBusy || suggestion.suggested_folder_id === null}
                    onClick={() =>
                      onAcceptSuggestion(
                        suggestion.id,
                        hasUsefulSuggestedName && applySuggestedName,
                        hasUsefulSuggestedName && applySuggestedName
                          ? suggestedNameDraft.trim() || null
                          : null,
                      )
                    }
                  >
                    <Check size={14} />
                    <span>Vorschlag annehmen</span>
                  </button>

                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={isBusy || flatFolders.length === 0}
                    onClick={() => setShowOverridePicker((v) => !v)}
                  >
                    <FolderInput size={14} />
                    <span>Anderen Ordner wählen</span>
                  </button>

                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    disabled={isBusy}
                    onClick={() => onIgnoreSuggestion(suggestion.id)}
                  >
                    <X size={14} />
                    <span>Ignorieren</span>
                  </button>
                </div>
              )}

              {hasPendingSuggestion && showOverridePicker && (
                <div className="override-picker">
                  <select
                    className="select-input"
                    value={overrideFolderId}
                    onChange={(e) => setOverrideFolderId(e.target.value)}
                  >
                    {flatFolders.map((f) => (
                      <option key={f.id} value={f.id}>
                        {f.relativePath}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    disabled={isBusy || !overrideFolderId}
                    onClick={() =>
                      onOverrideSuggestion(
                        suggestion.id,
                        Number(overrideFolderId),
                        hasUsefulSuggestedName && applySuggestedName,
                        hasUsefulSuggestedName && applySuggestedName
                          ? suggestedNameDraft.trim() || null
                          : null,
                      )
                    }
                  >
                    Einsortieren
                  </button>
                </div>
              )}
            </div>
          ) : (
            <p className="ai-empty-hint">
              Noch kein Vorschlag vorhanden. Klicke auf „Analysieren“, um das Dokument lokal
              auszuwerten (ohne automatisches Überschreiben).
            </p>
          )}
        </div>

        {/* Quick Folder Move directly inside Übersicht */}
        <div className="inspector-section">
          <div className="section-heading">Ordner-Ablage</div>
          <div className="inline-control">
            <select
              className="select-input"
              value={moveTargetId}
              onChange={(e) => setMoveTargetId(e.target.value)}
            >
              <option value="inbox">Posteingang (_inbox)</option>
              {flatFolders.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.relativePath}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              disabled={isBusy || !moveDirty}
              onClick={() =>
                onMoveDocument(
                  document.id,
                  moveTargetId === "inbox" ? null : Number(moveTargetId),
                )
              }
            >
              Verschieben
            </button>
          </div>
        </div>
          </>
        )}

        {/* TAB 2: Finanzen & Vertrag */}
        {inspectorTab === "finance" && (
          <>
        {/* Paket 2: Rechnung, IBAN (MOD-97) & GiroCode (EPC-QR) Card */}
        {!document.deleted_at && (
          <div className="inspector-section finance-card">
            <div className="section-heading-row">
              <span className="section-heading qa-heading">
                <Receipt size={12} />
                <span>Rechnung & GiroCode (EPC-QR)</span>
              </span>
              <div className="preview-header-right">
                {document.payment_status !== "none" && !editingFinance && (
                  <button
                    type="button"
                    className={`payment-toggle-pill payment-${document.payment_status}`}
                    disabled={isBusy}
                    onClick={() =>
                      onSetPaymentStatus(
                        document.id,
                        document.payment_status === "paid" ? "unpaid" : "paid",
                      )
                    }
                    title="Zahlstatus umschalten (Offen ↔ Bezahlt)"
                  >
                    <CheckCircle2 size={11} />
                    <span>
                      {document.payment_status === "paid" ? "Bezahlt" : "Offen"}
                    </span>
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-ghost btn-xs"
                  onClick={() => setEditingFinance((v) => !v)}
                >
                  <Edit3 size={11} />
                  <span>{editingFinance ? "Fertig" : "Bearbeiten"}</span>
                </button>
              </div>
            </div>

            {editingFinance ? (
              <form
                className="finance-edit-form"
                onSubmit={async (e) => {
                  e.preventDefault();
                  const parseOptNum = (s: string) => {
                    const cleaned = s.trim().replace(",", ".");
                    if (!cleaned) return null;
                    const n = Number(cleaned);
                    return Number.isFinite(n) ? n : null;
                  };
                  await onSaveFinance({
                    documentId: document.id,
                    invoiceAmount: parseOptNum(finAmount),
                    invoiceVatAmount: parseOptNum(finVat),
                    invoiceIban: finIban.trim() || null,
                    invoiceBic: finBic.trim() || null,
                    invoiceRecipient: finRecipient.trim() || null,
                    invoiceReference: finRef.trim() || null,
                    invoiceNumber: finInvNo.trim() || null,
                    paymentStatus: finStatus,
                  });
                  setEditingFinance(false);
                  setGiroCode(null);
                }}
              >
                <div className="meta-grid">
                  <label className="field-label">
                    <span>Betrag (EUR)</span>
                    <input
                      type="text"
                      className="text-input"
                      value={finAmount}
                      onChange={(e) => setFinAmount(e.target.value)}
                      placeholder="z. B. 149,90"
                    />
                  </label>
                  <label className="field-label">
                    <span>MwSt. (EUR)</span>
                    <input
                      type="text"
                      className="text-input"
                      value={finVat}
                      onChange={(e) => setFinVat(e.target.value)}
                      placeholder="z. B. 23,93"
                    />
                  </label>
                </div>
                <label className="field-label">
                  <span>IBAN (wird per MOD-97 geprüft)</span>
                  <input
                    type="text"
                    className="text-input"
                    value={finIban}
                    onChange={(e) => setFinIban(e.target.value)}
                    placeholder="DE89 3704 0044 0532 0130 00"
                  />
                </label>
                <div className="meta-grid">
                  <label className="field-label">
                    <span>BIC (optional)</span>
                    <input
                      type="text"
                      className="text-input"
                      value={finBic}
                      onChange={(e) => setFinBic(e.target.value)}
                      placeholder="COBADEFFXXX"
                    />
                  </label>
                  <label className="field-label">
                    <span>Zahlstatus</span>
                    <select
                      className="select-input"
                      value={finStatus}
                      onChange={(e) =>
                        setFinStatus(e.target.value as "none" | "unpaid" | "paid")
                      }
                    >
                      <option value="none">Keine Rechnung</option>
                      <option value="unpaid">Offen / Unbezahlt</option>
                      <option value="paid">Bezahlt</option>
                    </select>
                  </label>
                </div>
                <label className="field-label">
                  <span>Empfänger</span>
                  <input
                    type="text"
                    className="text-input"
                    value={finRecipient}
                    onChange={(e) => setFinRecipient(e.target.value)}
                    placeholder="Zahlungsempfänger"
                  />
                </label>
                <div className="meta-grid">
                  <label className="field-label">
                    <span>Rechnungsnr.</span>
                    <input
                      type="text"
                      className="text-input"
                      value={finInvNo}
                      onChange={(e) => setFinInvNo(e.target.value)}
                    />
                  </label>
                  <label className="field-label">
                    <span>Verwendungszweck</span>
                    <input
                      type="text"
                      className="text-input"
                      value={finRef}
                      onChange={(e) => setFinRef(e.target.value)}
                    />
                  </label>
                </div>
                <button
                  type="submit"
                  className="btn btn-primary btn-xs"
                  disabled={isBusy}
                >
                  <Save size={12} />
                  <span>Rechnungsdaten speichern</span>
                </button>
              </form>
            ) : document.invoice_amount !== null || document.invoice_iban !== null ? (
              <div className="finance-summary-body">
                <div className="finance-metrics-row">
                  {document.invoice_amount !== null && (
                    <div className="finance-metric">
                      <span>Betrag</span>
                      <strong>
                        {formatEuro(
                          document.invoice_amount,
                          document.invoice_currency ?? "EUR",
                        )}
                      </strong>
                    </div>
                  )}
                  {document.invoice_vat_amount !== null && (
                    <div className="finance-metric">
                      <span>davon MwSt.</span>
                      <strong>{formatEuro(document.invoice_vat_amount)}</strong>
                    </div>
                  )}
                  {document.invoice_number && (
                    <div className="finance-metric">
                      <span>Rechnungsnr.</span>
                      <strong>{document.invoice_number}</strong>
                    </div>
                  )}
                </div>

                {document.invoice_iban && (
                  <div className="iban-verified-row">
                    <code>
                      {document.invoice_iban.replace(/(.{4})/g, "$1 ").trim()}
                    </code>
                    <span className="iban-ok-badge">✓ MOD-97</span>
                  </div>
                )}
                {document.invoice_reference && (
                  <div className="muted-copy">
                    Verwendungszweck: <strong>{document.invoice_reference}</strong>
                  </div>
                )}

                {document.invoice_iban && (
                  <button
                    type="button"
                    className="btn btn-accent btn-xs ics-export-btn"
                    onClick={async () => {
                      if (giroCode) {
                        setGiroCode(null);
                        return;
                      }
                      setGiroError(null);
                      try {
                        const res = await api.generateGiroCode(document.id);
                        setGiroCode(res);
                      } catch (err) {
                        setGiroError(String(err));
                      }
                    }}
                  >
                    <QrCode size={13} />
                    <span>
                      {giroCode
                        ? "GiroCode ausblenden"
                        : "GiroCode-QR zum Bezahlen anzeigen"}
                    </span>
                  </button>
                )}

                {giroError && <div className="form-error">{giroError}</div>}

                {giroCode && (
                  <div className="girocode-panel">
                    <div
                      className="girocode-svg-frame"
                      dangerouslySetInnerHTML={{ __html: giroCode.svg }}
                    />
                    <div className="girocode-caption">
                      <strong>Mit Banking-App scannen (EPC-QR)</strong>
                      <span>{giroCode.recipient}</span>
                      <span>{giroCode.iban_formatted}</span>
                      {giroCode.amount !== null && (
                        <span>
                          {formatEuro(giroCode.amount, giroCode.currency)} ·{" "}
                          {giroCode.reference}
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </div>
            ) : (
              <div className="empty-tags-hint">
                Keine Rechnungsdaten erkannt. Klicke auf „Bearbeiten“ oder „Vision“, um Betrag &
                IBAN für den GiroCode zu erfassen.
              </div>
            )}
          </div>
        )}

        {/* Paket 2: Vertrag & Kündigungsfrist Card */}
        {!document.deleted_at && (
          <div className="inspector-section contract-inspector-card">
            <div className="section-heading-row">
              <span className="section-heading qa-heading">
                <FileSignature size={12} />
                <span>Vertrag & Kündigungsfrist</span>
              </span>
              <button
                type="button"
                className="btn btn-ghost btn-xs"
                onClick={() => setEditingContract((v) => !v)}
              >
                <Edit3 size={11} />
                <span>
                  {editingContract
                    ? "Schließen"
                    : document.is_contract
                      ? "Bearbeiten"
                      : "Als Vertrag erfassen"}
                </span>
              </button>
            </div>

            {editingContract ? (
              <form
                className="finance-edit-form"
                onSubmit={async (e) => {
                  e.preventDefault();
                  const costNum = cMonthlyCost.trim()
                    ? Number(cMonthlyCost.trim().replace(",", "."))
                    : null;
                  await onSaveContract({
                    documentId: document.id,
                    isContract: true,
                    contractStart: cStart.trim() || null,
                    contractEnd: cEnd.trim() || null,
                    noticePeriodDays: cNoticeDays.trim() ? Number(cNoticeDays) : null,
                    autoRenewalMonths: cRenewalMonths.trim()
                      ? Number(cRenewalMonths)
                      : null,
                    contractMonthlyCost:
                      costNum !== null && Number.isFinite(costNum) ? costNum : null,
                  });
                  setEditingContract(false);
                }}
              >
                <div className="meta-grid">
                  <label className="field-label">
                    <span>Vertragsbeginn</span>
                    <input
                      type="date"
                      className="text-input"
                      value={cStart}
                      onChange={(e) => setCStart(e.target.value)}
                    />
                  </label>
                  <label className="field-label">
                    <span>Vertragsende</span>
                    <input
                      type="date"
                      className="text-input"
                      value={cEnd}
                      onChange={(e) => setCEnd(e.target.value)}
                    />
                  </label>
                </div>
                <div className="meta-grid">
                  <label className="field-label">
                    <span>Kündigungsfrist (Tage)</span>
                    <input
                      type="number"
                      min={0}
                      className="text-input"
                      value={cNoticeDays}
                      onChange={(e) => setCNoticeDays(e.target.value)}
                      placeholder="z. B. 90"
                    />
                  </label>
                  <label className="field-label">
                    <span>Monatl. Kosten (EUR)</span>
                    <input
                      type="text"
                      className="text-input"
                      value={cMonthlyCost}
                      onChange={(e) => setCMonthlyCost(e.target.value)}
                      placeholder="z. B. 39,90"
                    />
                  </label>
                </div>
                <div className="inline-rename-actions">
                  {document.is_contract && (
                    <button
                      type="button"
                      className="btn btn-ghost btn-xs"
                      onClick={async () => {
                        await onSaveContract({
                          documentId: document.id,
                          isContract: false,
                          contractStart: null,
                          contractEnd: null,
                          noticePeriodDays: null,
                          autoRenewalMonths: null,
                          contractMonthlyCost: null,
                        });
                        setEditingContract(false);
                      }}
                    >
                      Kein Vertrag
                    </button>
                  )}
                  <button
                    type="submit"
                    className="btn btn-primary btn-xs"
                    disabled={isBusy}
                  >
                    <Save size={12} />
                    <span>Vertrag speichern</span>
                  </button>
                </div>
              </form>
            ) : document.is_contract ? (
              <div className="finance-summary-body">
                {document.cancel_by_date && (
                  <div className="cancel-countdown-pill urgent">
                    <CalendarClock size={12} />
                    <span>Spätestens kündigen bis: {document.cancel_by_date}</span>
                  </div>
                )}
                <div className="finance-metrics-row">
                  {document.contract_end && (
                    <div className="finance-metric">
                      <span>Ende</span>
                      <strong>{document.contract_end}</strong>
                    </div>
                  )}
                  {document.notice_period_days !== null && (
                    <div className="finance-metric">
                      <span>Frist</span>
                      <strong>{document.notice_period_days} Tage</strong>
                    </div>
                  )}
                  {document.contract_monthly_cost !== null && (
                    <div className="finance-metric">
                      <span>Kosten / Mon.</span>
                      <strong>{formatEuro(document.contract_monthly_cost)}</strong>
                    </div>
                  )}
                </div>
              </div>
            ) : (
              <div className="empty-tags-hint">
                Kein Vertrag — über „Als Vertrag erfassen“ berechnet DocVault automatisch dein
                spätestes Kündigungsdatum.
              </div>
            )}
          </div>
        )}

        {/* Paket 2: Semantisch ähnliche Dokumente / Mögliche Folgeversionen */}
        {!document.deleted_at && (
          <div className="inspector-section">
            <button
              type="button"
              className="btn btn-secondary btn-sm btn-full"
              onClick={() => onCreateRuleFromDoc(document)}
              title="Aus Absender & Ordner dieses Dokuments eine automatische Smart Rule erstellen"
            >
              <Zap size={13} />
              <span>Automatische Smart Rule aus diesem Beleg erstellen</span>
            </button>
          </div>
        )}
          </>
        )}

        {/* TAB 1 (continued): Local Document Q&A */}
        {inspectorTab === "overview" && (
        <div className="inspector-section qa-card">
          <div className="section-heading-row">
            <span className="section-heading qa-heading">
              <MessageSquareText size={12} />
              <span>Dokument fragen & zusammenfassen</span>
            </span>
            {qaResult && (
              <span className="source-pill">{qaResult.model}</span>
            )}
          </div>

          <div className="qa-quick-pills">
            <button
              type="button"
              className="qa-pill"
              disabled={qaLoading}
              onClick={() =>
                handleAskDocument(
                  "Fasse dieses Dokument kurz in 3-5 prägnanten Stichpunkten auf Deutsch zusammen: Worum geht es, wichtige Beträge, Daten und eventueller Handlungsbedarf.",
                )
              }
            >
              Zusammenfassen
            </button>
            <button
              type="button"
              className="qa-pill"
              disabled={qaLoading}
              onClick={() =>
                handleAskDocument(
                  "Liste alle Beträge, Zahlungsinformationen (IBAN, Verwendungszweck, Kundennummer) und Fristen aus diesem Dokument knapp und übersichtlich auf.",
                )
              }
            >
              Beträge & Fristen
            </button>
            <button
              type="button"
              className="qa-pill"
              disabled={qaLoading}
              onClick={() =>
                handleAskDocument(
                  "Muss ich aufgrund dieses Dokuments etwas tun (zahlen, kündigen, antworten, Termin beachten)? Antworte kurz und konkret.",
                )
              }
            >
              Was muss ich tun?
            </button>
          </div>

          <form
            className="qa-input-row"
            onSubmit={(e) => {
              e.preventDefault();
              handleAskDocument(qaQuestion);
            }}
          >
            <input
              type="text"
              className="text-input qa-input"
              value={qaQuestion}
              onChange={(e) => setQaQuestion(e.target.value)}
              placeholder="Frage an dieses Dokument stellen..."
              disabled={qaLoading}
            />
            <button
              type="submit"
              className="btn btn-primary btn-xs"
              disabled={qaLoading || !qaQuestion.trim()}
              title="Lokal mit Ollama beantworten"
            >
              {qaLoading ? <RefreshCw size={13} className="spin" /> : <Send size={13} />}
            </button>
          </form>

          {qaLoading && (
            <div className="qa-loading-note">
              Lokale KI liest das Dokument und antwortet…
            </div>
          )}

          {qaError && <div className="form-error">{qaError}</div>}

          {qaResult && !qaLoading && (
            <div className="qa-answer-box">
              <div className="qa-answer-text">{qaResult.answer}</div>
              <div className="qa-answer-footer">
                <button
                  type="button"
                  className="link-btn"
                  onClick={() => navigator.clipboard?.writeText(qaResult.answer)}
                >
                  <Copy size={11} />
                  <span>Antwort kopieren</span>
                </button>
                <button
                  type="button"
                  className="link-btn muted-link"
                  onClick={() => setQaResult(null)}
                >
                  Leeren
                </button>
              </div>
            </div>
          )}
        </div>
        )}

        {/* TAB 3: Details, Metadaten, Tags, Notizen, Links & Textvorschau */}
        {inspectorTab === "details" && (
          <>
        {similarDocs.length > 0 && !document.deleted_at && (
          <div className="inspector-section">
            <div className="section-heading-row">
              <span className="section-heading qa-heading">
                <Layers size={12} />
                <span>Ähnliche Dokumente / Folgeversionen</span>
              </span>
            </div>
            <div className="linked-docs-list">
              {similarDocs.map((hit) => (
                <button
                  key={hit.document.id}
                  type="button"
                  className="similar-doc-row"
                  onClick={() =>
                    onOpenDocument?.(hit.document.id, hit.document.file_name)
                  }
                  title={`${hit.relation_hint} (${Math.round(hit.similarity * 100)} % Ähnlichkeit)`}
                >
                  <FileText size={12} className="muted-icon" />
                  <span className="linked-doc-name">{hit.document.file_name}</span>
                  <span className="sim-pill">
                    {Math.round(hit.similarity * 100)} %
                  </span>
                </button>
              ))}
            </div>
          </div>
        )}

        {/* Manual Metadata & Deadlines */}
        <div className="inspector-section">
          <div className="section-heading">Metadaten, Frist & Tags</div>

          <div className="meta-grid">
            <label className="field-label">
              <span>Absender</span>
              <input
                type="text"
                className="text-input"
                value={senderDraft}
                onChange={(e) => setSenderDraft(e.target.value)}
                placeholder="z. B. Stadtwerke GmbH"
              />
            </label>

            <label className="field-label">
              <span>Dokumentdatum</span>
              <input
                type="date"
                className="text-input"
                value={dateDraft}
                onChange={(e) => setDateDraft(e.target.value)}
              />
            </label>
          </div>

          <div className="meta-grid">
            <label className="field-label">
              <span>Frist / Fälligkeit (optional)</span>
              <input
                type="date"
                className="text-input"
                value={dueDateDraft}
                onChange={(e) => setDueDateDraft(e.target.value)}
              />
            </label>

            <label className="field-label">
              <span>Frist-Art</span>
              <select
                className="select-input"
                value={dueLabelDraft}
                disabled={!dueDateDraft}
                onChange={(e) => setDueLabelDraft(e.target.value)}
              >
                <option value="Zahlbar bis">Zahlbar bis</option>
                <option value="Kündigungsfrist">Kündigungsfrist</option>
                <option value="Garantie bis">Garantie bis</option>
                <option value="Gültig bis">Gültig bis</option>
                <option value="Frist">Frist</option>
              </select>
            </label>
          </div>

          {document.due_date && !document.deleted_at && (
            <button
              type="button"
              className="btn btn-secondary btn-xs ics-export-btn"
              disabled={isBusy}
              onClick={() => onExportDeadlineIcs(document.id)}
              title="Frist inkl. Erinnerung (3 Tage vorher & am Tag) direkt an Apple Kalender übergeben"
            >
              <CalendarPlus size={13} />
              <span>In Apple Kalender übernehmen (.ics)</span>
            </button>
          )}

          {metadataDirty && (
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={isBusy}
              onClick={() =>
                onSaveMetadata(
                  document.id,
                  dateDraft.trim() || null,
                  dueDateDraft.trim() || null,
                  dueDateDraft.trim() ? dueLabelDraft.trim() || "Frist" : null,
                  senderDraft.trim() || null,
                )
              }
            >
              <Save size={14} />
              <span>Metadaten & Frist speichern</span>
            </button>
          )}

          {/* Archive Serial Number (ASN) */}
          <div className="asn-editor-row">
            <span className="field-label-inline">
              <Hash size={12} /> Archiv-Nr. (Papierordner)
            </span>
            {isEditingAsn ? (
              <div className="asn-edit-controls">
                <input
                  type="number"
                  min={1}
                  className="text-input asn-num-input"
                  value={asnDraft}
                  onChange={(e) => setAsnDraft(e.target.value)}
                  placeholder="z. B. 42"
                  autoFocus
                  onKeyDown={async (e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      const val = asnDraft.trim() ? Number(asnDraft.trim()) : null;
                      if (val === null || (!Number.isNaN(val) && val >= 1)) {
                        await onSetDocumentAsn(document.id, val);
                        setIsEditingAsn(false);
                      }
                    } else if (e.key === "Escape") {
                      setIsEditingAsn(false);
                    }
                  }}
                />
                <button
                  type="button"
                  className="btn btn-primary btn-xs"
                  disabled={isBusy}
                  onClick={async () => {
                    const val = asnDraft.trim() ? Number(asnDraft.trim()) : null;
                    if (val === null || (!Number.isNaN(val) && val >= 1)) {
                      await onSetDocumentAsn(document.id, val);
                      setIsEditingAsn(false);
                    }
                  }}
                >
                  OK
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-xs"
                  onClick={() => setIsEditingAsn(false)}
                >
                  <X size={12} />
                </button>
              </div>
            ) : document.asn !== null ? (
              <div className="asn-value-group">
                <span className="asn-pill">{formatAsn(document.asn)}</span>
                <button
                  type="button"
                  className="icon-btn-xs"
                  title="Archiv-Nr. manuell ändern"
                  onClick={() => {
                    setAsnDraft(String(document.asn));
                    setIsEditingAsn(true);
                  }}
                >
                  <Edit3 size={12} />
                </button>
                <button
                  type="button"
                  className="icon-btn-xs danger"
                  title="Archiv-Nr. entfernen"
                  onClick={() => onSetDocumentAsn(document.id, null)}
                >
                  <X size={12} />
                </button>
              </div>
            ) : (
              <button
                type="button"
                className="btn btn-secondary btn-xs"
                disabled={isBusy}
                onClick={() => onAssignNextAsn(document.id)}
                title="Nächste fortlaufende Archiv-Seriennummer (z. B. ASN-0001) vergeben"
              >
                <Hash size={12} />
                <span>ASN vergeben</span>
              </button>
            )}
          </div>

          {/* Tags Picker */}
          <div className="tag-editor-block">
            <span className="field-label-inline">
              <TagIcon size={12} /> Tags (z. B. Steuer 2026, Garantie)
            </span>
            <div className="tag-picker-chips">
              {allTags.map((tag) => {
                const active = assignedTagIds.has(tag.id);
                return (
                  <button
                    key={tag.id}
                    type="button"
                    disabled={isBusy}
                    className={`tag-toggle-chip ${active ? "active" : ""}`}
                    style={
                      active
                        ? { backgroundColor: tag.color, borderColor: tag.color, color: "#fff" }
                        : { borderColor: tag.color }
                    }
                    onClick={() => toggleTag(tag.id)}
                  >
                    {!active && (
                      <span
                        className="tag-color-dot"
                        style={{ backgroundColor: tag.color }}
                      />
                    )}
                    <span>{tag.name}</span>
                  </button>
                );
              })}
            </div>
            <form
              className="inline-tag-add-row"
              onSubmit={async (e) => {
                e.preventDefault();
                const name = newTagDraft.trim();
                if (!name) return;
                await onCreateAndAssignTag(document.id, name);
                setNewTagDraft("");
              }}
            >
              <input
                type="text"
                className="text-input tag-input-sm"
                value={newTagDraft}
                onChange={(e) => setNewTagDraft(e.target.value)}
                placeholder="Neuen Tag anlegen & zuweisen..."
              />
              <button
                type="submit"
                className="btn btn-secondary btn-xs"
                disabled={isBusy || !newTagDraft.trim()}
              >
                <Plus size={12} />
                <span>Tag</span>
              </button>
            </form>
          </div>
        </div>

        {/* Notes & Cross-References (Links) */}
        <div className="inspector-section">
          <div className="section-heading-row">
            <span className="section-heading qa-heading">
              <StickyNote size={12} />
              <span>Notizen & Querverweise</span>
            </span>
            <button
              type="button"
              className="btn btn-ghost btn-xs"
              onClick={() => setShowLinkPicker((v) => !v)}
              title="Mit einem anderen Dokument verknüpfen (z. B. Mahnung ↔ Rechnung)"
            >
              <Link2 size={12} />
              <span>Verknüpfen</span>
            </button>
          </div>

          {/* Linked Documents */}
          {document.linked_documents.length > 0 && (
            <div className="linked-docs-list">
              {document.linked_documents.map((link) => (
                <div key={link.link_id} className="linked-doc-item">
                  <span className="link-rel-pill">{link.relation_label}</span>
                  <button
                    type="button"
                    className="linked-doc-btn"
                    onClick={() =>
                      onOpenDocument?.(link.document_id, link.file_name)
                    }
                    title={`${link.file_name} im Tab öffnen`}
                  >
                    <FileText size={12} />
                    <span className="linked-doc-name">{link.file_name}</span>
                    {link.asn !== null && (
                      <span className="asn-mini-pill">
                        {formatAsn(link.asn)}
                      </span>
                    )}
                  </button>
                  <button
                    type="button"
                    className="icon-btn-xs danger"
                    onClick={() => onUnlinkDocument(document.id, link.link_id)}
                    title="Verknüpfung entfernen"
                  >
                    <X size={11} />
                  </button>
                </div>
              ))}
            </div>
          )}

          {showLinkPicker && (
            <div className="link-picker-box">
              <div className="link-picker-controls">
                <select
                  className="select-input select-compact"
                  value={linkRelation}
                  onChange={(e) => setLinkRelation(e.target.value)}
                >
                  <option value="Verknüpft">Verknüpft</option>
                  <option value="Mahnung zu">Mahnung zu</option>
                  <option value="Rechnung zu">Rechnung zu</option>
                  <option value="Nachtrag zu">Nachtrag zu</option>
                  <option value="Vertrag zu">Vertrag zu</option>
                  <option value="Beleg zu">Beleg zu</option>
                </select>
                <input
                  type="text"
                  className="text-input tag-input-sm"
                  value={linkSearch}
                  onChange={(e) => setLinkSearch(e.target.value)}
                  placeholder="Dokument suchen..."
                  autoFocus
                />
              </div>
              <div className="link-candidate-list">
                {linkCandidates.length === 0 ? (
                  <div className="empty-tags-hint">
                    Keine passenden Dokumente zum Verknüpfen gefunden.
                  </div>
                ) : (
                  linkCandidates.map((cand) => (
                    <button
                      key={cand.id}
                      type="button"
                      className="link-candidate-row"
                      onClick={async () => {
                        await onLinkDocuments(document.id, cand.id, linkRelation);
                        setShowLinkPicker(false);
                        setLinkSearch("");
                      }}
                    >
                      <FileText size={12} className="muted-icon" />
                      <span className="link-candidate-name">{cand.file_name}</span>
                      {cand.doc_date && (
                        <span className="muted-copy">{cand.doc_date}</span>
                      )}
                    </button>
                  ))
                )}
              </div>
            </div>
          )}

          {/* Timestamped Notes */}
          <form
            className="inline-tag-add-row"
            onSubmit={async (e) => {
              e.preventDefault();
              const trimmed = noteDraft.trim();
              if (!trimmed) return;
              await onAddDocumentNote(document.id, trimmed);
              setNoteDraft("");
            }}
          >
            <input
              type="text"
              className="text-input tag-input-sm"
              value={noteDraft}
              onChange={(e) => setNoteDraft(e.target.value)}
              placeholder="Notiz hinzufügen (z. B. Überwiesen am 14.05.)..."
            />
            <button
              type="submit"
              className="btn btn-secondary btn-xs"
              disabled={isBusy || !noteDraft.trim()}
            >
              <Plus size={12} />
              <span>Notiz</span>
            </button>
          </form>

          {document.notes.length > 0 && (
            <div className="notes-list">
              {document.notes.map((note) => (
                <div key={note.id} className="note-card">
                  <div className="note-content">{note.content}</div>
                  <div className="note-meta">
                    <span>{note.created_at.slice(0, 10)}</span>
                    <button
                      type="button"
                      className="icon-btn-xs danger"
                      onClick={() => onDeleteDocumentNote(document.id, note.id)}
                      title="Notiz löschen"
                    >
                      <X size={11} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>

        {/* Extracted Text Preview (hidden when full formatted viewer is open beside sidebar) */}
        {!hideTextPreview && (
          <div className="inspector-section">
            <div className="section-heading-row">
              <span className="section-heading">Vorschau (Extrahierter Text)</span>
              <div className="preview-header-right">
                <span className="char-counter">
                  {document.extracted_text.length.toLocaleString("de-DE")} Zeichen
                </span>
                <button
                  type="button"
                  className="btn btn-ghost btn-xs"
                  disabled={isBusy}
                  onClick={() => onReextractText(document.id)}
                  title="Text (inkl. lokalem macOS Vision OCR für Scan-PDFs) neu auslesen"
                >
                  <RefreshCw size={11} className={isBusy ? "spin" : ""} />
                  <span>OCR / Neu lesen</span>
                </button>
              </div>
            </div>

            {document.needs_ocr && (
              <div className="ocr-banner">
                <AlertTriangle size={14} />
                <span>
                  In diesem PDF konnte kein lesbarer Text erkannt werden (auch nicht per lokalem OCR).
                  Du kannst oben rechts „OCR / Neu lesen“ erneut versuchen.
                </span>
              </div>
            )}

            <div className="text-preview-box">
              {document.extracted_text.trim().length > 0 ? (
                <pre>{document.extracted_text}</pre>
              ) : (
                <span className="muted-copy">
                  Kein extrahierbarer Text für dieses Dokument verfügbar.
                </span>
              )}
            </div>
          </div>
        )}

        {/* Technical Local Info */}
        <div className="inspector-section tech-info">
          <div className="section-heading">Lokale Datei-Details</div>
          <div className="kv-row">
            <span>Pfad</span>
            <code className="mono-wrap" title={document.disk_path}>
              <HardDrive size={11} /> {document.disk_path}
            </code>
          </div>
          <div className="kv-row">
            <span>SHA-256</span>
            <button
              type="button"
              className="hash-copy-btn"
              onClick={copyHash}
              title="Vollständigen SHA-256 Hash kopieren"
            >
              <code>{document.sha256.slice(0, 18)}...</code>
              <Copy size={11} />
              <span>{copiedHash ? "Kopiert" : ""}</span>
            </button>
          </div>
          <div className="kv-row">
            <span>MIME-Typ</span>
            <code>{document.mime_type}</code>
          </div>

          <div className="danger-zone">
            {!document.deleted_at && (
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => onCreateRuleFromDoc(document)}
                title="Aus Absender & Ordner dieses Dokuments eine automatische Smart Rule erstellen"
              >
                <Zap size={13} />
                <span>Smart Rule erstellen</span>
              </button>
            )}
            {hideTextPreview && (
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                disabled={isBusy}
                onClick={() => onReextractText(document.id)}
                title="Text / lokales macOS Vision OCR neu auslesen"
              >
                <RefreshCw size={13} className={isBusy ? "spin" : ""} />
                <span>OCR / Neu lesen</span>
              </button>
            )}
            {document.deleted_at ? (
              <button
                type="button"
                className="btn btn-danger-outline btn-sm"
                disabled={isBusy}
                onClick={() => onPurgeDocument(document.id)}
              >
                <Trash2 size={14} />
                <span>Endgültig löschen</span>
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-danger-outline btn-sm"
                disabled={isBusy}
                onClick={() => onDeleteDocument(document.id)}
              >
                <Trash2 size={14} />
                <span>In den Papierkorb</span>
              </button>
            )}
          </div>
        </div>
          </>
        )}
      </div>
    </aside>
  );
};
