import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as pdfjsLib from "pdfjs-dist";
import type { PDFDocumentProxy, PDFPageProxy } from "pdfjs-dist";
import pdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Maximize2,
  RotateCw,
  Scissors,
  Search,
  Trash2,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";

pdfjsLib.GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

interface PdfCanvasViewerProps {
  base64Data: string;
  isBusy?: boolean;
  onRotatePage?: (pageNumber: number, degrees: number) => void;
  onDeletePage?: (pageNumber: number) => void;
  onSplitAfterPage?: (pageNumber: number) => void;
}

interface PositionedTextSpan {
  index: number;
  text: string;
  left: number;
  top: number;
  fontSize: number;
  scaleX: number;
  angleRad: number;
}

interface PdfSearchHit {
  pageNumber: number;
  spanIndex: number;
}

interface PdfPageCanvasProps {
  pdfDoc: PDFDocumentProxy;
  pageNumber: number;
  scale: number;
  searchQuery: string;
  activeHit: PdfSearchHit | null;
  onBecomeVisible: (pageNumber: number) => void;
}

const PdfPageCanvas: React.FC<PdfPageCanvasProps> = ({
  pdfDoc,
  pageNumber,
  scale,
  searchQuery,
  activeHit,
  onBecomeVisible,
}) => {
  const wrapperRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [inView, setInView] = useState(pageNumber <= 3);
  const [size, setSize] = useState<{ width: number; height: number } | null>(null);
  const [textSpans, setTextSpans] = useState<PositionedTextSpan[]>([]);

  useEffect(() => {
    const el = wrapperRef.current;
    if (!el) return;

    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            setInView(true);
            if (entry.intersectionRatio >= 0.35) {
              onBecomeVisible(pageNumber);
            }
          }
        }
      },
      {
        rootMargin: "350px 0px",
        threshold: [0.01, 0.4],
      },
    );

    observer.observe(el);
    return () => observer.disconnect();
  }, [pageNumber, onBecomeVisible]);

  useEffect(() => {
    if (!inView) return;
    let cancelled = false;
    let renderTask: ReturnType<PDFPageProxy["render"]> | null = null;

    pdfDoc
      .getPage(pageNumber)
      .then(async (page) => {
        if (cancelled) return;
        const viewport = page.getViewport({ scale });
        setSize({ width: viewport.width, height: viewport.height });

        const canvas = canvasRef.current;
        if (!canvas) return;

        const dpr = Math.min(window.devicePixelRatio || 1, 2.5);
        canvas.width = Math.floor(viewport.width * dpr);
        canvas.height = Math.floor(viewport.height * dpr);
        canvas.style.width = `${Math.floor(viewport.width)}px`;
        canvas.style.height = `${Math.floor(viewport.height)}px`;

        const transform = dpr !== 1 ? [dpr, 0, 0, dpr, 0, 0] : undefined;
        renderTask = page.render({
          canvas,
          viewport,
          transform,
        });

        // Build selectable & searchable transparent text overlay positioned over glyphs
        const textPromise = page.getTextContent().then((content) => {
          if (cancelled) return;
          const spans: PositionedTextSpan[] = [];
          content.items.forEach((rawItem, idx) => {
            if (!("str" in rawItem) || !rawItem.str) return;
            const tx = pdfjsLib.Util.transform(viewport.transform, rawItem.transform);
            const fontSize = Math.hypot(tx[2], tx[3]) || Math.hypot(tx[0], tx[1]) || 12;
            const angleRad = Math.atan2(tx[1], tx[0]);
            const scaleX = fontSize > 0 ? Math.hypot(tx[0], tx[1]) / fontSize : 1;
            spans.push({
              index: idx,
              text: rawItem.str,
              left: tx[4],
              top: tx[5] - fontSize * 0.85,
              fontSize,
              scaleX: Number.isFinite(scaleX) && scaleX > 0.2 ? scaleX : 1,
              angleRad,
            });
          });
          setTextSpans(spans);
        });

        await Promise.all([renderTask.promise, textPromise]);
      })
      .catch(() => {
        // Ignore cancelled render tasks during rapid zoom or rotation
      });

    return () => {
      cancelled = true;
      try {
        renderTask?.cancel();
      } catch {
        // ignore cancel errors
      }
    };
  }, [pdfDoc, pageNumber, scale, inView]);

  const lowerQuery = searchQuery.trim().toLowerCase();

  return (
    <div
      ref={wrapperRef}
      data-pdf-page={pageNumber}
      className="pdf-page-card"
      style={
        size
          ? { width: `${Math.floor(size.width)}px`, minHeight: `${Math.floor(size.height)}px` }
          : { width: "760px", minHeight: "980px" }
      }
    >
      <canvas ref={canvasRef} className="pdf-canvas" />

      {/* Transparent Selectable & Searchable PDF Text Layer */}
      <div className="pdf-text-layer">
        {textSpans.map((sp) => {
          const isMatch =
            lowerQuery.length > 0 && sp.text.toLowerCase().includes(lowerQuery);
          const isActive =
            isMatch &&
            activeHit?.pageNumber === pageNumber &&
            activeHit?.spanIndex === sp.index;

          return (
            <span
              key={sp.index}
              data-pdf-hit={isMatch ? `${pageNumber}-${sp.index}` : undefined}
              className={`pdf-text-span ${isMatch ? "pdf-hit" : ""} ${
                isActive ? "pdf-hit-active" : ""
              }`}
              style={{
                left: `${sp.left}px`,
                top: `${sp.top}px`,
                fontSize: `${sp.fontSize}px`,
                transform:
                  Math.abs(sp.angleRad) > 0.01 || Math.abs(sp.scaleX - 1) > 0.05
                    ? `rotate(${sp.angleRad}rad) scaleX(${sp.scaleX})`
                    : undefined,
              }}
            >
              {sp.text}
            </span>
          );
        })}
      </div>

      <span className="pdf-page-number">{pageNumber}</span>
    </div>
  );
};

function decodeBase64ToBytes(base64: string): Uint8Array {
  const binary = atob(base64);
  const len = binary.length;
  const bytes = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

export const PdfCanvasViewer: React.FC<PdfCanvasViewerProps> = ({
  base64Data,
  isBusy = false,
  onRotatePage,
  onDeletePage,
  onSplitAfterPage,
}) => {
  const stageRef = useRef<HTMLDivElement | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const [pdfDoc, setPdfDoc] = useState<PDFDocumentProxy | null>(null);
  const [pageCount, setPageCount] = useState(0);
  const [currentPage, setCurrentPage] = useState(1);
  const [fitScale, setFitScale] = useState(1.15);
  const [zoomMode, setZoomMode] = useState<"fit" | "manual">("fit");
  const [manualScale, setManualScale] = useState(1.15);
  const [basePageWidth, setBasePageWidth] = useState<number>(612);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  // In-PDF Cmd+F Search state
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [pageItemsIndex, setPageItemsIndex] = useState<Map<number, string[]>>(new Map());
  const [activeHitIdx, setActiveHitIdx] = useState(0);

  const effectiveScale = zoomMode === "fit" ? fitScale : manualScale;

  // Load PDF document locally in worker & index text items for instant Cmd+F
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setPageItemsIndex(new Map());

    const bytes = decodeBase64ToBytes(base64Data);
    const loadingTask = pdfjsLib.getDocument({ data: bytes });

    loadingTask.promise
      .then(async (doc) => {
        if (cancelled) return;
        setPdfDoc(doc);
        setPageCount(doc.numPages);
        setCurrentPage((prev) => Math.min(prev, Math.max(1, doc.numPages)));

        if (doc.numPages > 0) {
          const first = await doc.getPage(1);
          const vp = first.getViewport({ scale: 1 });
          if (!cancelled) {
            setBasePageWidth(vp.width || 612);
          }
        }
        if (!cancelled) {
          setLoading(false);
        }

        // Background-index page text items for instant Cmd+F search across all pages
        const indexMap = new Map<number, string[]>();
        for (let p = 1; p <= doc.numPages; p++) {
          if (cancelled) return;
          try {
            const page = await doc.getPage(p);
            const content = await page.getTextContent();
            const arr = content.items.map((item) => ("str" in item ? item.str : ""));
            indexMap.set(p, arr);
          } catch {
            // skip unreadable page
          }
        }
        if (!cancelled) {
          setPageItemsIndex(indexMap);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(`PDF konnte nicht gerendert werden: ${String(err)}`);
          setLoading(false);
        }
      });

    return () => {
      cancelled = true;
      loadingTask.destroy();
    };
  }, [base64Data]);

  // Compute all search hits across all pages
  const hits = useMemo<PdfSearchHit[]>(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return [];
    const found: PdfSearchHit[] = [];
    for (let p = 1; p <= pageCount; p++) {
      const items = pageItemsIndex.get(p);
      if (!items) continue;
      items.forEach((txt, idx) => {
        if (txt && txt.toLowerCase().includes(q)) {
          found.push({ pageNumber: p, spanIndex: idx });
        }
      });
    }
    return found;
  }, [searchQuery, pageCount, pageItemsIndex]);

  useEffect(() => {
    setActiveHitIdx(0);
  }, [searchQuery]);

  const activeHit = hits[activeHitIdx] ?? null;

  const scrollToHit = useCallback((hit: PdfSearchHit) => {
    setCurrentPage(hit.pageNumber);
    const pageEl = stageRef.current?.querySelector(`[data-pdf-page="${hit.pageNumber}"]`);
    pageEl?.scrollIntoView({ behavior: "smooth", block: "center" });
    setTimeout(() => {
      const spanEl = stageRef.current?.querySelector(
        `[data-pdf-hit="${hit.pageNumber}-${hit.spanIndex}"]`,
      );
      spanEl?.scrollIntoView({ behavior: "smooth", block: "center" });
    }, 120);
  }, []);

  useEffect(() => {
    if (activeHit) {
      scrollToHit(activeHit);
    }
  }, [activeHit, scrollToHit]);

  // Keep Fit-to-Width responsive when window or right sidebar toggles
  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;

    const recomputeFit = () => {
      const available = Math.max(320, el.clientWidth - 72);
      const targetWidth = Math.min(available, 920);
      const nextFit = Math.max(0.55, Math.min(2.2, targetWidth / basePageWidth));
      setFitScale(nextFit);
    };

    recomputeFit();
    const ro = new ResizeObserver(recomputeFit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [basePageWidth]);

  // Keyboard shortcuts: Cmd+F (search in PDF), Cmd+ / Cmd- / Cmd0 (zoom)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        setSearchOpen(true);
        setTimeout(() => searchInputRef.current?.focus(), 20);
        return;
      }
      if (e.key === "Escape" && searchOpen) {
        setSearchOpen(false);
        setSearchQuery("");
        return;
      }
      if (!(e.metaKey || e.ctrlKey)) return;
      if (e.key === "=" || e.key === "+") {
        e.preventDefault();
        setZoomMode("manual");
        setManualScale((s) =>
          Math.min(2.5, Number(((zoomMode === "fit" ? fitScale : s) + 0.15).toFixed(2))),
        );
      } else if (e.key === "-") {
        e.preventDefault();
        setZoomMode("manual");
        setManualScale((s) =>
          Math.max(0.5, Number(((zoomMode === "fit" ? fitScale : s) - 0.15).toFixed(2))),
        );
      } else if (e.key === "0") {
        e.preventDefault();
        setZoomMode("fit");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [fitScale, zoomMode, searchOpen]);

  const jumpToPage = (target: number) => {
    const clamped = Math.max(1, Math.min(pageCount, target));
    setCurrentPage(clamped);
    const pageEl = stageRef.current?.querySelector(`[data-pdf-page="${clamped}"]`);
    pageEl?.scrollIntoView({ behavior: "smooth", block: "start" });
  };

  const handleZoomOut = () => {
    const base = zoomMode === "fit" ? fitScale : manualScale;
    setZoomMode("manual");
    setManualScale(Math.max(0.5, Number((base - 0.15).toFixed(2))));
  };

  const handleZoomIn = () => {
    const base = zoomMode === "fit" ? fitScale : manualScale;
    setZoomMode("manual");
    setManualScale(Math.min(2.5, Number((base + 0.15).toFixed(2))));
  };

  const nextHit = () => {
    if (hits.length === 0) return;
    setActiveHitIdx((i) => (i + 1) % hits.length);
  };

  const prevHit = () => {
    if (hits.length === 0) return;
    setActiveHitIdx((i) => (i - 1 + hits.length) % hits.length);
  };

  return (
    <div className="viewer-canvas-wrap">
      {/* Floating Cmd+F In-PDF Search Bar */}
      {searchOpen && (
        <div className="in-doc-search-bar">
          <Search size={14} className="muted-icon" />
          <input
            ref={searchInputRef}
            type="text"
            className="in-doc-search-input"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Im PDF suchen (IBAN, Nummer, Text)..."
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                if (e.shiftKey) prevHit();
                else nextHit();
              } else if (e.key === "Escape") {
                setSearchOpen(false);
                setSearchQuery("");
              }
            }}
          />
          <span className="in-doc-search-count">
            {searchQuery.trim()
              ? hits.length > 0
                ? `${activeHitIdx + 1} / ${hits.length}`
                : "0 Treffer"
              : ""}
          </span>
          <button
            type="button"
            className="pill-icon-btn"
            disabled={hits.length === 0}
            onClick={prevHit}
            title="Vorheriger Treffer (⇧Enter)"
          >
            <ChevronUp size={14} />
          </button>
          <button
            type="button"
            className="pill-icon-btn"
            disabled={hits.length === 0}
            onClick={nextHit}
            title="Nächster Treffer (Enter)"
          >
            <ChevronDown size={14} />
          </button>
          <button
            type="button"
            className="pill-icon-btn"
            onClick={() => {
              setSearchOpen(false);
              setSearchQuery("");
            }}
            title="Suche schließen (Esc)"
          >
            <X size={14} />
          </button>
        </div>
      )}

      <div ref={stageRef} className="viewer-stage pdf-stage">
        {loading && <div className="viewer-state-box">Lade PDF-Seiten...</div>}
        {error && <div className="viewer-state-box viewer-error">{error}</div>}
        {!loading && !error && pdfDoc && (
          <div className="pdf-pages-stack">
            {Array.from({ length: pageCount }, (_, i) => i + 1).map((pageNum) => (
              <PdfPageCanvas
                key={pageNum}
                pdfDoc={pdfDoc}
                pageNumber={pageNum}
                scale={effectiveScale}
                searchQuery={searchQuery}
                activeHit={activeHit}
                onBecomeVisible={setCurrentPage}
              />
            ))}
          </div>
        )}
      </div>

      {/* Floating Glassmorphic Bottom Pill Toolbar (Navigation, Zoom, Search, Rotate, Delete Page) */}
      {!loading && !error && pageCount > 0 && (
        <div className="floating-viewer-pill">
          <div className="pill-group">
            <button
              type="button"
              className="pill-icon-btn"
              disabled={currentPage <= 1}
              onClick={() => jumpToPage(currentPage - 1)}
              title="Vorherige Seite"
            >
              <ChevronLeft size={15} />
            </button>
            <span className="pill-readout">
              Seite {currentPage} / {pageCount}
            </span>
            <button
              type="button"
              className="pill-icon-btn"
              disabled={currentPage >= pageCount}
              onClick={() => jumpToPage(currentPage + 1)}
              title="Nächste Seite"
            >
              <ChevronRight size={15} />
            </button>
          </div>

          <span className="pill-divider" />

          <div className="pill-group">
            <button
              type="button"
              className="pill-icon-btn"
              onClick={handleZoomOut}
              title="Verkleinern (⌘-)"
            >
              <ZoomOut size={15} />
            </button>
            <span className="pill-readout">{Math.round(effectiveScale * 100)} %</span>
            <button
              type="button"
              className="pill-icon-btn"
              onClick={handleZoomIn}
              title="Vergrößern (⌘+)"
            >
              <ZoomIn size={15} />
            </button>
            <button
              type="button"
              className={`pill-text-btn ${zoomMode === "fit" ? "active" : ""}`}
              onClick={() => setZoomMode("fit")}
              title="An Fensterbreite anpassen (⌘0)"
            >
              <Maximize2 size={12} />
              <span>Anpassen</span>
            </button>
          </div>

          <span className="pill-divider" />

          <div className="pill-group">
            <button
              type="button"
              className={`pill-icon-btn ${searchOpen ? "active" : ""}`}
              onClick={() => {
                setSearchOpen((v) => !v);
                setTimeout(() => searchInputRef.current?.focus(), 20);
              }}
              title="Im PDF suchen (⌘F)"
            >
              <Search size={14} />
            </button>

            {onRotatePage && (
              <button
                type="button"
                className="pill-text-btn"
                disabled={isBusy}
                onClick={() => onRotatePage(currentPage, 90)}
                title={`Seite ${currentPage} um 90° im Uhrzeigersinn drehen & speichern`}
              >
                <RotateCw size={13} />
                <span>90°</span>
              </button>
            )}

            {onSplitAfterPage && pageCount >= 2 && currentPage < pageCount && (
              <button
                type="button"
                className="pill-text-btn"
                disabled={isBusy}
                onClick={() => {
                  if (
                    window.confirm(
                      `PDF nach Seite ${currentPage} in zwei neue Dokumente trennen?\n\n• Teil 1: Seiten 1–${currentPage}\n• Teil 2: Seiten ${currentPage + 1}–${pageCount}\n\nDas Original bleibt sicher erhalten.`,
                    )
                  ) {
                    onSplitAfterPage(currentPage);
                  }
                }}
                title={`PDF nach Seite ${currentPage} in zwei neue PDFs trennen`}
              >
                <Scissors size={13} />
                <span>Trennen</span>
              </button>
            )}

            {onDeletePage && pageCount > 1 && (
              <button
                type="button"
                className="pill-icon-btn danger-pill-btn"
                disabled={isBusy}
                onClick={() => {
                  if (
                    window.confirm(
                      `Seite ${currentPage} dauerhaft aus diesem PDF entfernen?`,
                    )
                  ) {
                    onDeletePage(currentPage);
                  }
                }}
                title={`Seite ${currentPage} aus diesem PDF entfernen`}
              >
                <Trash2 size={14} />
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
};
