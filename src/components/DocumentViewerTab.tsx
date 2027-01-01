import React, { useEffect, useMemo, useState } from "react";
import {
  ArrowLeft,
  Check,
  ChevronDown,
  ChevronUp,
  Code2,
  Columns2,
  Edit3,
  EyeOff,
  FileDiff,
  FileSpreadsheet,
  FileText,
  Folder as FolderIcon,
  FolderOpen,
  Hash,
  Mail,
  PanelRight,
  PanelRightClose,
  Paperclip,
  Printer,
  Search,
  Share,
  Type,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { api, formatAsn, formatBytes, formatEuro } from "../api";
import type {
  CompressPdfResult,
  DocumentDetail,
  DocumentDiffResult,
  DocumentStatus,
  DocumentSummary,
  DocumentViewerData,
  FolderTreeNode,
  RedactPdfResult,
  RichBlock,
  SheetData,
  Tag,
  TextRun,
} from "../types";
import { DocumentInspector } from "./DocumentInspector";
import { PdfCanvasViewer } from "./PdfCanvasViewer";
import { PdfRedactModal } from "./PdfRedactModal";

interface DocumentViewerTabProps {
  documentId: number;
  flatFolders: FolderTreeNode[];
  allTags: Tag[];
  confidenceThreshold: number;
  isBusy: boolean;
  refreshSignal: number;
  onBackToVault: () => void;
  onCloseTab: (documentId: number) => void;
  onRenameDocument: (documentId: number, newName: string) => Promise<void>;
  onPrintDocument: (documentId: number, fileName: string) => void;
  onShareDocuments: (documentIds: number[], anchorEl: HTMLElement | null) => void;
  onRevealInFinder: (documentId: number) => void;
  onRotatePdfPage: (documentId: number, pageNumber: number, degrees: number) => Promise<void>;
  onDeletePdfPage: (documentId: number, pageNumber: number) => Promise<void>;
  onSplitPdfDocument: (documentId: number, splitAfterPage: number) => Promise<void>;
  onPdfRedacted: (res: RedactPdfResult) => void;
  onPdfCompressed: (res: CompressPdfResult) => void;
  onOpenDocument: (documentId: number, fileName: string) => void;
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

function renderRuns(runs: TextRun[]): React.ReactNode {
  return runs.map((run, idx) => {
    let content: React.ReactNode = run.text;
    if (run.bold) content = <strong>{content}</strong>;
    if (run.italic) content = <em>{content}</em>;
    if (run.underline) content = <u>{content}</u>;
    return <React.Fragment key={idx}>{content}</React.Fragment>;
  });
}

function renderInlineMarkdown(line: string): React.ReactNode {
  // Safe inline markdown formatter (bold, italic, inline code) without raw HTML injection
  const tokens = line.split(/(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*)/g);
  return tokens.map((tok, idx) => {
    if (tok.startsWith("`") && tok.endsWith("`") && tok.length > 2) {
      return (
        <code key={idx} className="md-inline-code">
          {tok.slice(1, -1)}
        </code>
      );
    }
    if (tok.startsWith("**") && tok.endsWith("**") && tok.length > 4) {
      return <strong key={idx}>{tok.slice(2, -2)}</strong>;
    }
    if (tok.startsWith("*") && tok.endsWith("*") && tok.length > 2) {
      return <em key={idx}>{tok.slice(1, -1)}</em>;
    }
    return <React.Fragment key={idx}>{tok}</React.Fragment>;
  });
}

const MarkdownSheet: React.FC<{ content: string; fontSize: number }> = ({
  content,
  fontSize,
}) => {
  const elements = useMemo(() => {
    const lines = content.split("\n");
    const out: React.ReactNode[] = [];
    let i = 0;

    while (i < lines.length) {
      const line = lines[i];
      const trimmed = line.trim();

      if (trimmed.length === 0) {
        i++;
        continue;
      }

      // Fenced code block
      if (trimmed.startsWith("```")) {
        const codeLines: string[] = [];
        i++;
        while (i < lines.length && !lines[i].trim().startsWith("```")) {
          codeLines.push(lines[i]);
          i++;
        }
        i++; // closing fence
        out.push(
          <pre key={`code-${i}`} className="md-code-block">
            <code>{codeLines.join("\n")}</code>
          </pre>,
        );
        continue;
      }

      // Horizontal rule
      if (/^([-*_]){3,}$/.test(trimmed)) {
        out.push(<hr key={`hr-${i}`} className="paper-hr" />);
        i++;
        continue;
      }

      // Headings
      const headingMatch = /^(#{1,4})\s+(.+)$/.exec(trimmed);
      if (headingMatch) {
        const lvl = headingMatch[1].length;
        const text = headingMatch[2];
        if (lvl === 1) out.push(<h1 key={`h-${i}`}>{renderInlineMarkdown(text)}</h1>);
        else if (lvl === 2) out.push(<h2 key={`h-${i}`}>{renderInlineMarkdown(text)}</h2>);
        else if (lvl === 3) out.push(<h3 key={`h-${i}`}>{renderInlineMarkdown(text)}</h3>);
        else out.push(<h4 key={`h-${i}`}>{renderInlineMarkdown(text)}</h4>);
        i++;
        continue;
      }

      // Blockquote
      if (trimmed.startsWith(">")) {
        const quoteLines: string[] = [];
        while (i < lines.length && lines[i].trim().startsWith(">")) {
          quoteLines.push(lines[i].trim().replace(/^>\s?/, ""));
          i++;
        }
        out.push(
          <blockquote key={`bq-${i}`} className="paper-quote">
            {quoteLines.map((ql, idx) => (
              <p key={idx}>{renderInlineMarkdown(ql)}</p>
            ))}
          </blockquote>,
        );
        continue;
      }

      // Markdown table
      if (
        trimmed.includes("|") &&
        i + 1 < lines.length &&
        /^\|?[\s:-]+\|[\s|:-]+$/.test(lines[i + 1].trim())
      ) {
        const parseRow = (rowLine: string) =>
          rowLine
            .trim()
            .replace(/^\|/, "")
            .replace(/\|$/, "")
            .split("|")
            .map((c) => c.trim());

        const headers = parseRow(trimmed);
        i += 2;
        const bodyRows: string[][] = [];
        while (i < lines.length && lines[i].trim().includes("|")) {
          bodyRows.push(parseRow(lines[i]));
          i++;
        }
        out.push(
          <div key={`tbl-${i}`} className="paper-table-wrap">
            <table className="paper-table">
              <thead>
                <tr>
                  {headers.map((h, idx) => (
                    <th key={idx}>{renderInlineMarkdown(h)}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {bodyRows.map((r, rIdx) => (
                  <tr key={rIdx}>
                    {r.map((cell, cIdx) => (
                      <td key={cIdx}>{renderInlineMarkdown(cell)}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>,
        );
        continue;
      }

      // Unordered list
      if (/^[-*+]\s+/.test(trimmed)) {
        const items: string[] = [];
        while (i < lines.length && /^[-*+]\s+/.test(lines[i].trim())) {
          items.push(lines[i].trim().replace(/^[-*+]\s+/, ""));
          i++;
        }
        out.push(
          <ul key={`ul-${i}`} className="paper-list">
            {items.map((item, idx) => (
              <li key={idx}>{renderInlineMarkdown(item)}</li>
            ))}
          </ul>,
        );
        continue;
      }

      // Ordered list
      if (/^\d+\.\s+/.test(trimmed)) {
        const items: string[] = [];
        while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
          items.push(lines[i].trim().replace(/^\d+\.\s+/, ""));
          i++;
        }
        out.push(
          <ol key={`ol-${i}`} className="paper-list">
            {items.map((item, idx) => (
              <li key={idx}>{renderInlineMarkdown(item)}</li>
            ))}
          </ol>,
        );
        continue;
      }

      // Regular paragraph
      const paraLines: string[] = [];
      while (
        i < lines.length &&
        lines[i].trim().length > 0 &&
        !lines[i].trim().startsWith("#") &&
        !lines[i].trim().startsWith("```") &&
        !lines[i].trim().startsWith(">") &&
        !/^[-*+]\s+/.test(lines[i].trim()) &&
        !/^\d+\.\s+/.test(lines[i].trim())
      ) {
        paraLines.push(lines[i].trim());
        i++;
      }
      out.push(
        <p key={`p-${i}`}>{renderInlineMarkdown(paraLines.join(" "))}</p>,
      );
    }

    return out;
  }, [content]);

  return (
    <article className="paper-sheet" style={{ fontSize: `${fontSize}px` }}>
      {elements.length > 0 ? (
        elements
      ) : (
        <p className="muted-copy">Dieses Markdown-Dokument ist leer.</p>
      )}
    </article>
  );
};

const RichDocSheet: React.FC<{ blocks: RichBlock[]; fontSize: number }> = ({
  blocks,
  fontSize,
}) => {
  return (
    <article className="paper-sheet" style={{ fontSize: `${fontSize}px` }}>
      {blocks.length === 0 ? (
        <p className="muted-copy">Kein formatierter Inhalt in diesem Dokument gefunden.</p>
      ) : (
        blocks.map((block, idx) => {
          if (block.type === "heading") {
            if (block.level <= 1) return <h1 key={idx}>{renderRuns(block.runs)}</h1>;
            if (block.level === 2) return <h2 key={idx}>{renderRuns(block.runs)}</h2>;
            if (block.level === 3) return <h3 key={idx}>{renderRuns(block.runs)}</h3>;
            return <h4 key={idx}>{renderRuns(block.runs)}</h4>;
          }
          if (block.type === "list_item") {
            return (
              <div
                key={idx}
                className="rich-list-item"
                style={{ paddingLeft: `${18 + block.level * 18}px` }}
              >
                <span className="rich-bullet">•</span>
                <span>{renderRuns(block.runs)}</span>
              </div>
            );
          }
          if (block.type === "table") {
            const [head, ...body] = block.rows;
            return (
              <div key={idx} className="paper-table-wrap">
                <table className="paper-table">
                  {head && (
                    <thead>
                      <tr>
                        {head.map((cell, ci) => (
                          <th key={ci}>{cell}</th>
                        ))}
                      </tr>
                    </thead>
                  )}
                  <tbody>
                    {body.map((row, ri) => (
                      <tr key={ri}>
                        {row.map((cell, ci) => (
                          <td key={ci}>{cell}</td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          }
          return <p key={idx}>{renderRuns(block.runs)}</p>;
        })
      )}
    </article>
  );
};

const SpreadsheetViewer: React.FC<{ sheets: SheetData[] }> = ({ sheets }) => {
  const [activeSheetIdx, setActiveSheetIdx] = useState(0);
  const [filterText, setFilterText] = useState("");

  useEffect(() => {
    setActiveSheetIdx(0);
    setFilterText("");
  }, [sheets]);

  const currentSheet = sheets[activeSheetIdx] ?? sheets[0];
  const filteredRows = useMemo(() => {
    if (!currentSheet) return [];
    const q = filterText.trim().toLowerCase();
    if (!q) return currentSheet.rows;
    return currentSheet.rows.filter((row) =>
      row.some((cell) => cell.toLowerCase().includes(q)),
    );
  }, [currentSheet, filterText]);

  if (!currentSheet) {
    return (
      <div className="viewer-stage">
        <div className="viewer-state-box">Keine Tabellenblätter gefunden.</div>
      </div>
    );
  }

  return (
    <div className="spreadsheet-shell">
      <div className="spreadsheet-bar">
        <div className="spreadsheet-search-wrap">
          <Search size={14} className="muted-icon" />
          <input
            type="text"
            className="spreadsheet-search"
            value={filterText}
            onChange={(e) => setFilterText(e.target.value)}
            placeholder="Tabelle durchsuchen..."
          />
          {filterText && (
            <button
              type="button"
              className="search-clear"
              onClick={() => setFilterText("")}
            >
              <X size={13} />
            </button>
          )}
        </div>
        <span className="spreadsheet-stats">
          {filteredRows.length.toLocaleString("de-DE")} Zeilen · {currentSheet.headers.length} Spalten
          {currentSheet.truncated
            ? ` (Anzeige auf 2.000 von ${currentSheet.total_rows.toLocaleString("de-DE")} begrenzt)`
            : ""}
        </span>
      </div>

      <div className="spreadsheet-scroll">
        <table className="spreadsheet-table">
          <thead>
            <tr>
              <th className="row-num-col">#</th>
              {currentSheet.headers.map((header, idx) => (
                <th key={idx}>{header || `Spalte ${idx + 1}`}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {filteredRows.map((row, rIdx) => (
              <tr key={rIdx}>
                <td className="row-num-col">{rIdx + 1}</td>
                {row.map((cell, cIdx) => (
                  <td key={cIdx}>{cell}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      {sheets.length > 1 && (
        <div className="sheet-tabs-bar">
          {sheets.map((s, idx) => (
            <button
              key={s.name}
              type="button"
              className={`sheet-tab-btn ${idx === activeSheetIdx ? "active" : ""}`}
              onClick={() => setActiveSheetIdx(idx)}
            >
              <FileSpreadsheet size={13} />
              <span>{s.name}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
};

const EmailSheet: React.FC<{
  from: string;
  to: string;
  subject: string;
  date: string;
  body: string;
  attachments: string[];
  fontSize: number;
}> = ({ from, to, subject, date, body, attachments, fontSize }) => {
  return (
    <article className="paper-sheet email-sheet" style={{ fontSize: `${fontSize}px` }}>
      <div className="email-header-card">
        <div className="email-subject-row">
          <Mail size={18} className="muted-icon" />
          <h2>{subject || "(Ohne Betreff)"}</h2>
        </div>
        <div className="email-meta-grid">
          {from && (
            <div>
              <span>Von:</span> <strong>{from}</strong>
            </div>
          )}
          {to && (
            <div>
              <span>An:</span> <span>{to}</span>
            </div>
          )}
          {date && (
            <div>
              <span>Datum:</span> <span>{date}</span>
            </div>
          )}
        </div>
        {attachments.length > 0 && (
          <div className="email-attachments-row">
            <Paperclip size={13} />
            <span>Importierte & verknüpfte Anhänge:</span>
            {attachments.map((att) => (
              <span key={att} className="meta-chip">
                {att}
              </span>
            ))}
          </div>
        )}
      </div>
      <pre className="plain-text-pre sans email-body-pre">{body}</pre>
    </article>
  );
};

export const DocumentViewerTab: React.FC<DocumentViewerTabProps> = ({
  documentId,
  flatFolders,
  allTags,
  confidenceThreshold,
  isBusy,
  refreshSignal,
  onBackToVault,
  onCloseTab,
  onRenameDocument,
  onPrintDocument,
  onShareDocuments,
  onRevealInFinder,
  onRotatePdfPage,
  onDeletePdfPage,
  onSplitPdfDocument,
  onPdfRedacted,
  onPdfCompressed,
  onOpenDocument,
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
  const [detail, setDetail] = useState<DocumentDetail | null>(null);
  const [viewerData, setViewerData] = useState<DocumentViewerData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [viewerReloadKey, setViewerReloadKey] = useState(0);

  const [showSidebar, setShowSidebar] = useState(true);
  const [paperFontSize, setPaperFontSize] = useState(15);
  const [showMarkdownSource, setShowMarkdownSource] = useState(false);
  const [plainMonospace, setPlainMonospace] = useState(false);
  const [showLineNumbers, setShowLineNumbers] = useState(false);
  const [isRenamingHeader, setIsRenamingHeader] = useState(false);
  const [headerNameDraft, setHeaderNameDraft] = useState("");
  const [docSearchOpen, setDocSearchOpen] = useState(false);
  const [docSearchQuery, setDocSearchQuery] = useState("");
  const docSearchInputRef = React.useRef<HTMLInputElement | null>(null);

  // Paket 3: PDF Redact/Compress Modal & Split-View Document Comparison + Text-Diff
  const [showRedactModal, setShowRedactModal] = useState(false);
  const [splitCompareOpen, setSplitCompareOpen] = useState(false);
  const [compareMode, setCompareMode] = useState<"side-by-side" | "diff">("side-by-side");
  const [compareCandidates, setCompareCandidates] = useState<DocumentSummary[]>([]);
  const [compareDocId, setCompareDocId] = useState<number | null>(null);
  const [compareViewerData, setCompareViewerData] = useState<DocumentViewerData | null>(null);
  const [diffResult, setDiffResult] = useState<DocumentDiffResult | null>(null);
  const [loadingCompare, setLoadingCompare] = useState(false);

  // Load candidate docs when Split-View Compare opens
  useEffect(() => {
    if (!splitCompareOpen) return;
    api
      .listDocuments({})
      .then((docs) => {
        const others = docs.filter((d) => d.id !== documentId);
        setCompareCandidates(others);
        if (compareDocId === null && others[0]) {
          setCompareDocId(others[0].id);
        }
      })
      .catch(() => {});
  }, [splitCompareOpen, documentId, compareDocId]);

  // Load right-side document viewer & line-by-line text diff
  useEffect(() => {
    if (!splitCompareOpen || compareDocId === null) return;
    let cancelled = false;
    setLoadingCompare(true);
    Promise.all([
      api.getDocumentViewerData(compareDocId),
      api.compareDocumentsDiff(documentId, compareDocId),
    ])
      .then(([vData, diff]) => {
        if (!cancelled) {
          setCompareViewerData(vData);
          setDiffResult(diff);
          setLoadingCompare(false);
        }
      })
      .catch(() => {
        if (!cancelled) setLoadingCompare(false);
      });
    return () => {
      cancelled = true;
    };
  }, [splitCompareOpen, documentId, compareDocId]);

  const isPaperViewer =
    viewerData?.kind === "rich_doc" ||
    viewerData?.kind === "markdown" ||
    viewerData?.kind === "email" ||
    viewerData?.kind === "plain_text";

  useEffect(() => {
    if (!isPaperViewer && viewerData?.kind !== "spreadsheet") return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        if (viewerData?.kind === "spreadsheet") {
          const inp = document.querySelector<HTMLInputElement>(".spreadsheet-search");
          inp?.focus();
          inp?.select();
        } else {
          setDocSearchOpen(true);
          setTimeout(() => docSearchInputRef.current?.focus(), 20);
        }
      } else if (e.key === "Escape" && docSearchOpen) {
        setDocSearchOpen(false);
        setDocSearchQuery("");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isPaperViewer, viewerData?.kind, docSearchOpen]);

  const runWindowFind = (backwards: boolean) => {
    const q = docSearchQuery.trim();
    if (!q) return;
    const win = window as unknown as {
      find?: (
        str: string,
        caseSensitive?: boolean,
        backwards?: boolean,
        wrapAround?: boolean,
      ) => boolean;
    };
    win.find?.(q, false, backwards, true);
  };

  // Load viewer content whenever documentId changes
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setShowMarkdownSource(false);

    Promise.all([
      api.getDocumentDetail(documentId),
      api.getDocumentViewerData(documentId),
    ])
      .then(([docDetail, data]) => {
        if (cancelled) return;
        setDetail(docDetail);
        setViewerData(data);
        setLoading(false);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(String(err));
        setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [documentId, viewerReloadKey]);

  // Keep metadata/suggestions fresh when mutations occur (e.g. filed, classified, metadata edited)
  useEffect(() => {
    if (refreshSignal === 0) return;
    let cancelled = false;
    api
      .getDocumentDetail(documentId)
      .then((docDetail) => {
        if (!cancelled) setDetail(docDetail);
      })
      .catch(() => {
        // Document might have been deleted
      });
    return () => {
      cancelled = true;
    };
  }, [documentId, refreshSignal]);

  const ext = detail?.file_name.includes(".")
    ? detail.file_name.split(".").pop()?.toUpperCase() ?? "DOK"
    : "DOK";

  return (
    <div className={`viewer-workspace ${showSidebar ? "with-sidebar" : "full-width"}`}>
      <div className="viewer-main">
        {/* Clean Minimalist Sub-Header */}
        <div className="viewer-subbar">
          <div className="viewer-subbar-left">
            <button
              type="button"
              className="btn btn-ghost btn-xs"
              onClick={onBackToVault}
              title="Zurück zur Ordneransicht"
            >
              <ArrowLeft size={14} />
              <span>Tresor</span>
            </button>

            <span className="subbar-sep" />

            <span className={`mini-ext-pill ext-${ext.toLowerCase()}`}>{ext}</span>

            {isRenamingHeader && detail ? (
              <div className="subbar-rename-wrap">
                <input
                  type="text"
                  className="text-input subbar-rename-input"
                  value={headerNameDraft}
                  onChange={(e) => setHeaderNameDraft(e.target.value)}
                  autoFocus
                  onKeyDown={async (e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      const cleaned = headerNameDraft.trim();
                      if (cleaned) {
                        try {
                          await onRenameDocument(detail.id, cleaned);
                          setIsRenamingHeader(false);
                        } catch {
                          // handled via toast
                        }
                      }
                    } else if (e.key === "Escape") {
                      setIsRenamingHeader(false);
                    }
                  }}
                />
                <button
                  type="button"
                  className="icon-btn-xs"
                  onClick={async () => {
                    const cleaned = headerNameDraft.trim();
                    if (cleaned) {
                      try {
                        await onRenameDocument(detail.id, cleaned);
                        setIsRenamingHeader(false);
                      } catch {
                        // handled via toast
                      }
                    }
                  }}
                  title="Speichern"
                >
                  <Check size={13} />
                </button>
                <button
                  type="button"
                  className="icon-btn-xs"
                  onClick={() => setIsRenamingHeader(false)}
                  title="Abbrechen"
                >
                  <X size={13} />
                </button>
              </div>
            ) : (
              <>
                <span
                  className="viewer-doc-title viewer-doc-title-editable"
                  title={detail ? `${detail.file_name} (Klicken zum Umbenennen)` : undefined}
                  onClick={() => {
                    if (!detail) return;
                    const dot = detail.file_name.lastIndexOf(".");
                    setHeaderNameDraft(dot > 0 ? detail.file_name.slice(0, dot) : detail.file_name);
                    setIsRenamingHeader(true);
                  }}
                >
                  {detail?.file_name ?? "Lade Dokument..."}
                </span>
                {detail && (
                  <button
                    type="button"
                    className="icon-btn-xs"
                    onClick={() => {
                      const dot = detail.file_name.lastIndexOf(".");
                      setHeaderNameDraft(dot > 0 ? detail.file_name.slice(0, dot) : detail.file_name);
                      setIsRenamingHeader(true);
                    }}
                    title="Dokument umbenennen"
                  >
                    <Edit3 size={12} />
                  </button>
                )}
              </>
            )}

            {detail && (
              <>
                {detail.asn !== null && (
                  <span className="asn-mini-pill" title="Archiv-Seriennummer">
                    <Hash size={10} />
                    {formatAsn(detail.asn)?.replace("ASN-", "")}
                  </span>
                )}
                <span className={`status-badge status-${detail.status}`}>
                  {STATUS_LABELS[detail.status]}
                </span>
                <span className="viewer-folder-chip">
                  <FolderIcon size={12} />
                  {detail.folder_path ? `/${detail.folder_path}` : "Posteingang"}
                </span>
                <span className="viewer-size-chip">{formatBytes(detail.file_size)}</span>
              </>
            )}
          </div>

          <div className="viewer-subbar-right">
            {detail && (
              <>
                <button
                  type="button"
                  className={`btn btn-ghost btn-xs ${splitCompareOpen ? "active-toggle" : ""}`}
                  onClick={() => {
                    setSplitCompareOpen((v) => !v);
                    if (!splitCompareOpen) setShowSidebar(false);
                  }}
                  title="Zwei Dokumente nebeneinander vergleichen inkl. Text-Diff"
                >
                  <Columns2 size={14} />
                  <span>Vergleichen</span>
                </button>
                {viewerData?.kind === "pdf" && !detail.is_encrypted && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-xs"
                    disabled={isBusy}
                    onClick={() => setShowRedactModal(true)}
                    title="Sensible Stellen dauerhaft schwärzen (Redaction) oder PDF komprimieren"
                  >
                    <EyeOff size={14} />
                    <span>Schwärzen</span>
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-ghost btn-xs"
                  disabled={isBusy}
                  onClick={() => onPrintDocument(detail.id, detail.file_name)}
                  title="Dokument drucken (⌘P)"
                >
                  <Printer size={14} />
                  <span>Drucken</span>
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-xs"
                  disabled={isBusy}
                  onClick={(e) => onShareDocuments([detail.id], e.currentTarget)}
                  title="Über macOS teilen (AirDrop, Mail, WhatsApp…)"
                >
                  <Share size={14} />
                  <span>Teilen</span>
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  disabled={isBusy}
                  onClick={() => onRevealInFinder(detail.id)}
                  title="Im Finder anzeigen"
                >
                  <FolderOpen size={14} />
                </button>
                <span className="subbar-sep" />
              </>
            )}
            <button
              type="button"
              className={`btn btn-ghost btn-xs ${showSidebar ? "active-toggle" : ""}`}
              onClick={() => setShowSidebar((v) => !v)}
              title={showSidebar ? "KI- & Detailleiste ausblenden" : "KI- & Detailleiste einblenden"}
            >
              {showSidebar ? <PanelRightClose size={15} /> : <PanelRight size={15} />}
              <span>Details & KI</span>
            </button>
            <button
              type="button"
              className="icon-btn"
              onClick={() => onCloseTab(documentId)}
              title="Dokument-Tab schließen (⌘W)"
            >
              <X size={15} />
            </button>
          </div>
        </div>

        {/* Rendered Document Surface (Single OR Split-View Compare / Text-Diff) */}
        {splitCompareOpen && (
          <div className="split-compare-toolbar">
            <div className="split-compare-left">
              <Columns2 size={14} className="muted-icon" />
              <span>Vergleichen mit:</span>
              <select
                className="select-input select-compact"
                value={compareDocId ?? ""}
                onChange={(e) =>
                  setCompareDocId(e.target.value ? Number(e.target.value) : null)
                }
              >
                {compareCandidates.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.file_name} {c.doc_date ? `(${c.doc_date})` : ""}
                  </option>
                ))}
              </select>
            </div>
            <div className="split-compare-right">
              {diffResult && (
                <div className="diff-stats-strip">
                  <span className="sim-pill">{diffResult.similarity_percent} % gleich</span>
                  <span className="diff-stat-add">+{diffResult.added_lines}</span>
                  <span className="diff-stat-del">-{diffResult.removed_lines}</span>
                  {diffResult.amount_delta !== null && diffResult.amount_delta !== 0 && (
                    <span className="diff-stat-delta">
                      Betrag: {diffResult.amount_delta > 0 ? "+" : ""}
                      {formatEuro(diffResult.amount_delta)}
                    </span>
                  )}
                  {diffResult.monthly_cost_delta !== null &&
                    diffResult.monthly_cost_delta !== 0 && (
                      <span className="diff-stat-delta">
                        Mtl.: {diffResult.monthly_cost_delta > 0 ? "+" : ""}
                        {formatEuro(diffResult.monthly_cost_delta)}
                      </span>
                    )}
                </div>
              )}
              <button
                type="button"
                className={`filter-pill ${compareMode === "side-by-side" ? "active" : ""}`}
                onClick={() => setCompareMode("side-by-side")}
              >
                <Columns2 size={12} /> Nebeneinander
              </button>
              <button
                type="button"
                className={`filter-pill ${compareMode === "diff" ? "active" : ""}`}
                onClick={() => setCompareMode("diff")}
              >
                <FileDiff size={12} /> Text-Diff
              </button>
              <button
                type="button"
                className="icon-btn-xs"
                onClick={() => setSplitCompareOpen(false)}
                title="Vergleich schließen"
              >
                <X size={14} />
              </button>
            </div>
          </div>
        )}

        <div
          className={`viewer-content-area ${
            splitCompareOpen && compareMode === "side-by-side" ? "viewer-split-grid" : ""
          }`}
        >
          {splitCompareOpen && compareMode === "diff" ? (
            <div className="diff-viewer-scroll">
              {loadingCompare || !diffResult ? (
                <div className="viewer-state-box">Berechne Text-Diff…</div>
              ) : (
                <div className="diff-sheet">
                  <div className="diff-sheet-header">
                    <span>
                      Links (Alt): <strong>{diffResult.left_document.file_name}</strong>
                    </span>
                    <span>
                      Rechts (Neu): <strong>{diffResult.right_document.file_name}</strong>
                    </span>
                  </div>
                  <div className="diff-lines-list">
                    {diffResult.lines.map((line, idx) => (
                      <div key={idx} className={`diff-line diff-${line.kind}`}>
                        <span className="diff-ln">
                          {line.left_line ?? ""}
                        </span>
                        <span className="diff-ln">
                          {line.right_line ?? ""}
                        </span>
                        <span className="diff-sign">
                          {line.kind === "added" ? "+" : line.kind === "removed" ? "−" : " "}
                        </span>
                        <span className="diff-text">{line.text}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          ) : (
          <div className="viewer-primary-pane">
          {isPaperViewer && docSearchOpen && (
            <div className="in-doc-search-bar">
              <Search size={14} className="muted-icon" />
              <input
                ref={docSearchInputRef}
                type="text"
                className="in-doc-search-input"
                value={docSearchQuery}
                onChange={(e) => setDocSearchQuery(e.target.value)}
                placeholder="Im Dokument suchen..."
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    runWindowFind(e.shiftKey);
                  } else if (e.key === "Escape") {
                    setDocSearchOpen(false);
                    setDocSearchQuery("");
                  }
                }}
              />
              <button
                type="button"
                className="pill-icon-btn"
                onClick={() => runWindowFind(true)}
                title="Vorheriger Treffer"
              >
                <ChevronUp size={14} />
              </button>
              <button
                type="button"
                className="pill-icon-btn"
                onClick={() => runWindowFind(false)}
                title="Nächster Treffer"
              >
                <ChevronDown size={14} />
              </button>
              <button
                type="button"
                className="pill-icon-btn"
                onClick={() => {
                  setDocSearchOpen(false);
                  setDocSearchQuery("");
                }}
                title="Suche schließen"
              >
                <X size={14} />
              </button>
            </div>
          )}
          {loading ? (
            <div className="viewer-stage">
              <div className="viewer-state-box">
                <FileText size={24} className="muted-icon" />
                <span>Dokument wird lokal geladen...</span>
              </div>
            </div>
          ) : error ? (
            <div className="viewer-stage">
              <div className="viewer-state-box viewer-error">{error}</div>
            </div>
          ) : viewerData?.kind === "pdf" ? (
            <PdfCanvasViewer
              base64Data={viewerData.base64_data}
              isBusy={isBusy}
              onRotatePage={async (pageNum, deg) => {
                await onRotatePdfPage(documentId, pageNum, deg);
                setViewerReloadKey((k) => k + 1);
              }}
              onDeletePage={async (pageNum) => {
                await onDeletePdfPage(documentId, pageNum);
                setViewerReloadKey((k) => k + 1);
              }}
              onSplitAfterPage={async (pageNum) => {
                await onSplitPdfDocument(documentId, pageNum);
              }}
            />
          ) : viewerData?.kind === "spreadsheet" ? (
            <SpreadsheetViewer sheets={viewerData.sheets} />
          ) : viewerData?.kind === "rich_doc" ? (
            <div className="viewer-canvas-wrap">
              <div className="viewer-stage paper-stage">
                <RichDocSheet blocks={viewerData.blocks} fontSize={paperFontSize} />
              </div>
              <div className="floating-viewer-pill">
                <button
                  type="button"
                  className="pill-icon-btn"
                  onClick={() => setPaperFontSize((s) => Math.max(12, s - 1))}
                  title="Schrift kleiner"
                >
                  <ZoomOut size={14} />
                </button>
                <span className="pill-readout">{paperFontSize} px</span>
                <button
                  type="button"
                  className="pill-icon-btn"
                  onClick={() => setPaperFontSize((s) => Math.min(22, s + 1))}
                  title="Schrift größer"
                >
                  <ZoomIn size={14} />
                </button>
              </div>
            </div>
          ) : viewerData?.kind === "markdown" ? (
            <div className="viewer-canvas-wrap">
              <div className="viewer-stage paper-stage">
                {showMarkdownSource ? (
                  <article className="paper-sheet" style={{ fontSize: `${paperFontSize - 1}px` }}>
                    <pre className="plain-text-pre mono">{viewerData.content}</pre>
                  </article>
                ) : (
                  <MarkdownSheet content={viewerData.content} fontSize={paperFontSize} />
                )}
              </div>
              <div className="floating-viewer-pill">
                <button
                  type="button"
                  className={`pill-text-btn ${!showMarkdownSource ? "active" : ""}`}
                  onClick={() => setShowMarkdownSource(false)}
                >
                  <Type size={13} />
                  <span>Leseansicht</span>
                </button>
                <button
                  type="button"
                  className={`pill-text-btn ${showMarkdownSource ? "active" : ""}`}
                  onClick={() => setShowMarkdownSource(true)}
                >
                  <Code2 size={13} />
                  <span>Quelltext</span>
                </button>
                <span className="pill-divider" />
                <button
                  type="button"
                  className="pill-icon-btn"
                  onClick={() => setPaperFontSize((s) => Math.max(12, s - 1))}
                  title="Schrift kleiner"
                >
                  <ZoomOut size={14} />
                </button>
                <span className="pill-readout">{paperFontSize} px</span>
                <button
                  type="button"
                  className="pill-icon-btn"
                  onClick={() => setPaperFontSize((s) => Math.min(22, s + 1))}
                  title="Schrift größer"
                >
                  <ZoomIn size={14} />
                </button>
              </div>
            </div>
          ) : viewerData?.kind === "email" ? (
            <div className="viewer-canvas-wrap">
              <div className="viewer-stage paper-stage">
                <EmailSheet
                  from={viewerData.from}
                  to={viewerData.to}
                  subject={viewerData.subject}
                  date={viewerData.date}
                  body={viewerData.body}
                  attachments={viewerData.attachments}
                  fontSize={paperFontSize}
                />
              </div>
            </div>
          ) : viewerData?.kind === "plain_text" ? (
            <div className="viewer-canvas-wrap">
              <div className="viewer-stage paper-stage">
                <article className="paper-sheet" style={{ fontSize: `${paperFontSize}px` }}>
                  {showLineNumbers ? (
                    <div className={`lined-text ${plainMonospace ? "mono" : "sans"}`}>
                      {viewerData.content.split("\n").map((line, idx) => (
                        <div key={idx} className="lined-row">
                          <span className="line-num">{idx + 1}</span>
                          <span className="line-body">{line || " "}</span>
                        </div>
                      ))}
                    </div>
                  ) : (
                    <pre className={`plain-text-pre ${plainMonospace ? "mono" : "sans"}`}>
                      {viewerData.content}
                    </pre>
                  )}
                </article>
              </div>
              <div className="floating-viewer-pill">
                <button
                  type="button"
                  className={`pill-text-btn ${!plainMonospace ? "active" : ""}`}
                  onClick={() => setPlainMonospace(false)}
                >
                  <Type size={13} />
                  <span>Leseschrift</span>
                </button>
                <button
                  type="button"
                  className={`pill-text-btn ${plainMonospace ? "active" : ""}`}
                  onClick={() => setPlainMonospace(true)}
                >
                  <Code2 size={13} />
                  <span>Monospace</span>
                </button>
                <button
                  type="button"
                  className={`pill-text-btn ${showLineNumbers ? "active" : ""}`}
                  onClick={() => setShowLineNumbers((v) => !v)}
                  title="Zeilennummern umschalten"
                >
                  <Hash size={13} />
                </button>
                <span className="pill-divider" />
                <button
                  type="button"
                  className="pill-icon-btn"
                  onClick={() => setPaperFontSize((s) => Math.max(12, s - 1))}
                  title="Schrift kleiner"
                >
                  <ZoomOut size={14} />
                </button>
                <span className="pill-readout">{paperFontSize} px</span>
                <button
                  type="button"
                  className="pill-icon-btn"
                  onClick={() => setPaperFontSize((s) => Math.min(22, s + 1))}
                  title="Schrift größer"
                >
                  <ZoomIn size={14} />
                </button>
              </div>
            </div>
          ) : null}
          </div>
          )}

          {splitCompareOpen && compareMode === "side-by-side" && (
            <div className="viewer-secondary-pane">
              {loadingCompare || !compareViewerData ? (
                <div className="viewer-stage">
                  <div className="viewer-state-box">Lade Vergleichsdokument…</div>
                </div>
              ) : compareViewerData.kind === "pdf" ? (
                <PdfCanvasViewer base64Data={compareViewerData.base64_data} />
              ) : compareViewerData.kind === "spreadsheet" ? (
                <SpreadsheetViewer sheets={compareViewerData.sheets} />
              ) : compareViewerData.kind === "rich_doc" ? (
                <div className="viewer-stage paper-stage">
                  <RichDocSheet blocks={compareViewerData.blocks} fontSize={paperFontSize} />
                </div>
              ) : compareViewerData.kind === "markdown" ? (
                <div className="viewer-stage paper-stage">
                  <MarkdownSheet content={compareViewerData.content} fontSize={paperFontSize} />
                </div>
              ) : compareViewerData.kind === "email" ? (
                <div className="viewer-stage paper-stage">
                  <EmailSheet
                    from={compareViewerData.from}
                    to={compareViewerData.to}
                    subject={compareViewerData.subject}
                    date={compareViewerData.date}
                    body={compareViewerData.body}
                    attachments={compareViewerData.attachments}
                    fontSize={paperFontSize}
                  />
                </div>
              ) : (
                <div className="viewer-stage paper-stage">
                  <article className="paper-sheet" style={{ fontSize: `${paperFontSize}px` }}>
                    <pre className="plain-text-pre sans">{compareViewerData.content}</pre>
                  </article>
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {showRedactModal && detail && (
        <PdfRedactModal
          documentId={detail.id}
          fileName={detail.file_name}
          fileSize={detail.file_size}
          onClose={() => setShowRedactModal(false)}
          onRedacted={(res) => {
            onPdfRedacted(res);
            if (!res.created_copy) setViewerReloadKey((k) => k + 1);
          }}
          onCompressed={(res) => {
            onPdfCompressed(res);
            if (!res.created_copy) setViewerReloadKey((k) => k + 1);
          }}
        />
      )}

      {/* Collapsible Right AI & Metadata Sidebar */}
      {showSidebar && (
        <DocumentInspector
          document={detail}
          flatFolders={flatFolders}
          allTags={allTags}
          confidenceThreshold={confidenceThreshold}
          isBusy={isBusy}
          hideTextPreview
          onOpenDocument={onOpenDocument}
          onRenameDocument={onRenameDocument}
          onPrintDocument={onPrintDocument}
          onShareDocuments={onShareDocuments}
          onRevealInFinder={onRevealInFinder}
          onMarkActionDone={onMarkActionDone}
          onExportDeadlineIcs={onExportDeadlineIcs}
          onAssignNextAsn={onAssignNextAsn}
          onSetDocumentAsn={onSetDocumentAsn}
          onAddDocumentNote={onAddDocumentNote}
          onDeleteDocumentNote={onDeleteDocumentNote}
          onLinkDocuments={onLinkDocuments}
          onUnlinkDocument={onUnlinkDocument}
          onRestoreDocument={onRestoreDocument}
          onPurgeDocument={onPurgeDocument}
          onVisionAnalyze={onVisionAnalyze}
          onSaveFinance={onSaveFinance}
          onSetPaymentStatus={onSetPaymentStatus}
          onSaveContract={onSaveContract}
          onCreateRuleFromDoc={onCreateRuleFromDoc}
          onClassifySingle={onClassifySingle}
          onAcceptSuggestion={onAcceptSuggestion}
          onOverrideSuggestion={onOverrideSuggestion}
          onIgnoreSuggestion={onIgnoreSuggestion}
          onMoveDocument={onMoveDocument}
          onSaveMetadata={onSaveMetadata}
          onUpdateDocumentTags={onUpdateDocumentTags}
          onCreateAndAssignTag={onCreateAndAssignTag}
          onReextractText={onReextractText}
          onDeleteDocument={onDeleteDocument}
        />
      )}
    </div>
  );
};
