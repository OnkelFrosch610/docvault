import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Command,
  FileText,
  FolderLock,
  LayoutGrid,
  Palette,
  PanelLeft,
  PanelLeftClose,
  Sparkles,
  X,
} from "lucide-react";
import {
  api,
  buildFolderTree,
  flattenFolderTree,
  formatAsn,
  formatBytes,
  formatEuro,
  MOD_KEY,
} from "./api";
import { AiSettingsModal } from "./components/AiSettingsModal";
import { ArchiveChatView } from "./components/ArchiveChatView";
import { BatchInspector } from "./components/BatchInspector";
import { CommandPalette } from "./components/CommandPalette";
import { ContractsView } from "./components/ContractsView";
import { DesignStudioModal } from "./components/DesignStudioModal";
import { DocumentInspector } from "./components/DocumentInspector";
import { DocumentList } from "./components/DocumentList";
import { DocumentViewerTab } from "./components/DocumentViewerTab";
import { FolderModal, type FolderModalMode } from "./components/FolderModal";
import { FolderTree } from "./components/FolderTree";
import { SmartRulesModal } from "./components/SmartRulesModal";
import { VaultLockOverlay } from "./components/VaultLockOverlay";
import {
  applyDesignConfig,
  getPaletteMeta,
  getStyleMeta,
  loadDesignConfig,
  saveDesignConfig,
  type DesignConfig,
} from "./theme";
import type {
  ActiveView,
  AiStatus,
  BatchSuggestionDecision,
  CompressPdfResult,
  ContractOverview,
  DocumentDetail,
  DocumentStatus,
  DocumentSummary,
  Folder,
  FolderTreeNode,
  HybridSearchResultItem,
  ImportReport,
  OpenDocumentTab,
  RedactPdfResult,
  SearchResultItem,
  SecurityStatus,
  SmartFolder,
  SmartFolderFilter,
  SmartRule,
  SmartRuleInput,
  Tag,
  VaultInfo,
} from "./types";

interface ToastMessage {
  id: number;
  kind: "info" | "success" | "warning" | "error";
  text: string;
  action?: {
    label: string;
    onClick: () => void;
  };
}

export function App() {
  const [design, setDesign] = useState<DesignConfig>(() => loadDesignConfig());
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [showDesignStudio, setShowDesignStudio] = useState(false);

  const activePaletteMeta = useMemo(
    () => getPaletteMeta(design.palette),
    [design.palette],
  );
  const activeStyleMeta = useMemo(
    () => getStyleMeta(design.style),
    [design.style],
  );
  const theme = activePaletteMeta.mode;

  const [vaultInfo, setVaultInfo] = useState<VaultInfo | null>(null);
  const [aiStatus, setAiStatus] = useState<AiStatus | null>(null);
  const [securityStatus, setSecurityStatus] = useState<SecurityStatus | null>(null);
  const [folders, setFolders] = useState<Folder[]>([]);
  const [smartFolders, setSmartFolders] = useState<SmartFolder[]>([]);
  const [smartRules, setSmartRules] = useState<SmartRule[]>([]);
  const [contractOverview, setContractOverview] = useState<ContractOverview | null>(null);
  const [loadingContracts, setLoadingContracts] = useState(false);
  const [tags, setTags] = useState<Tag[]>([]);
  const [activeView, setActiveView] = useState<ActiveView>({ kind: "inbox" });
  const [statusFilter, setStatusFilter] = useState<DocumentStatus | "all">("all");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [senderFilter, setSenderFilter] = useState("");
  const [searchQuery, setSearchQuery] = useState("");
  const [searchEverywhere, setSearchEverywhere] = useState(false);
  const [hybridSearchEnabled, setHybridSearchEnabled] = useState(true);

  const [documents, setDocuments] = useState<DocumentSummary[]>([]);
  const [searchResults, setSearchResults] = useState<SearchResultItem[] | null>(null);
  const [hybridResults, setHybridResults] = useState<HybridSearchResultItem[] | null>(null);

  // Multi-select state (supports marquee selection, Cmd/Ctrl-click, Shift-range, Cmd+A)
  const [selectedDocIds, setSelectedDocIds] = useState<number[]>([]);
  const [lastClickedDocId, setLastClickedDocId] = useState<number | null>(null);
  const [selectedDocDetail, setSelectedDocDetail] = useState<DocumentDetail | null>(null);

  // Minimalist Focus Tabs (Option 1)
  const [openTabs, setOpenTabs] = useState<OpenDocumentTab[]>([]);
  const [activeTab, setActiveTab] = useState<"vault" | number>("vault");
  const [viewerRefreshSignal, setViewerRefreshSignal] = useState(0);

  const [isLoadingDocs, setIsLoadingDocs] = useState(false);
  const [isClassifying, setIsClassifying] = useState(false);
  const [isInspectorBusy, setIsInspectorBusy] = useState(false);
  const [isExternalDragOver, setIsExternalDragOver] = useState(false);

  const [folderModal, setFolderModal] = useState<FolderModalMode | null>(null);
  const [showAiModal, setShowAiModal] = useState(false);
  const [showSmartRulesModal, setShowSmartRulesModal] = useState(false);
  const [rulePrefill, setRulePrefill] = useState<SmartRuleInput | null>(null);
  const [showCommandPalette, setShowCommandPalette] = useState(false);
  const [lastDeletedUndo, setLastDeletedUndo] = useState<{
    ids: number[];
    label: string;
  } | null>(null);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);

  const pushToast = useCallback(
    (
      kind: ToastMessage["kind"],
      text: string,
      action?: ToastMessage["action"],
    ) => {
      const id = Date.now() + Math.random();
      setToasts((prev) => [...prev.slice(-3), { id, kind, text, action }]);
      setTimeout(() => {
        setToasts((prev) => prev.filter((t) => t.id !== id));
      }, action ? 7500 : 5200);
    },
    [],
  );

  useEffect(() => {
    applyDesignConfig(design);
    saveDesignConfig(design);
  }, [design]);

  const toggleLightDarkMode = useCallback(() => {
    setDesign((prev) => ({
      ...prev,
      palette:
        getPaletteMeta(prev.palette).mode === "dark"
          ? "studio-editorial"
          : "obsidian-ember",
    }));
  }, []);

  const folderTree = useMemo(() => buildFolderTree(folders), [folders]);
  const flatFolders = useMemo(() => flattenFolderTree(folderTree), [folderTree]);

  const activeFolder = useMemo<FolderTreeNode | null>(() => {
    if (activeView.kind !== "folder") return null;
    return flatFolders.find((f) => f.id === activeView.folderId) ?? null;
  }, [activeView, flatFolders]);

  const activeTag = useMemo<Tag | null>(() => {
    if (activeView.kind !== "tag") return null;
    return tags.find((t) => t.id === activeView.tagId) ?? null;
  }, [activeView, tags]);

  const activeSmartFolder = useMemo<SmartFolder | null>(() => {
    if (activeView.kind !== "smart") return null;
    return smartFolders.find((sf) => sf.id === activeView.smartFolderId) ?? null;
  }, [activeView, smartFolders]);

  const visibleDocuments = useMemo<DocumentSummary[]>(() => {
    if (activeView.kind === "contracts") {
      return contractOverview?.contracts ?? [];
    }
    if (searchQuery.trim().length > 0) {
      if (hybridSearchEnabled && hybridResults) {
        return hybridResults.map((r) => r.document);
      }
      if (searchResults) {
        return searchResults.map((r) => r.document);
      }
    }
    return documents;
  }, [
    activeView.kind,
    contractOverview,
    documents,
    searchQuery,
    hybridSearchEnabled,
    hybridResults,
    searchResults,
  ]);

  const selectedDocuments = useMemo<DocumentSummary[]>(() => {
    if (selectedDocIds.length === 0) return [];
    const byId = new Map(visibleDocuments.map((d) => [d.id, d]));
    return selectedDocIds
      .map((id) => byId.get(id))
      .filter((d): d is DocumentSummary => d !== undefined);
  }, [selectedDocIds, visibleDocuments]);

  const singleSelectedDocId =
    selectedDocIds.length === 1 ? selectedDocIds[0] : null;

  // Prune selection when items disappear from current view (e.g. after filing/deleting)
  useEffect(() => {
    const visibleSet = new Set(visibleDocuments.map((d) => d.id));
    setSelectedDocIds((prev) => {
      const filtered = prev.filter((id) => visibleSet.has(id));
      return filtered.length === prev.length ? prev : filtered;
    });
  }, [visibleDocuments]);

  const handleOpenDocumentTab = useCallback((documentId: number, fileName: string) => {
    setOpenTabs((prev) => {
      if (prev.some((t) => t.documentId === documentId)) {
        return prev.map((t) =>
          t.documentId === documentId ? { ...t, fileName } : t,
        );
      }
      return [...prev, { documentId, fileName }];
    });
    setActiveTab(documentId);
  }, []);

  const handleCloseDocumentTab = useCallback((documentId: number) => {
    setOpenTabs((prev) => {
      const idx = prev.findIndex((t) => t.documentId === documentId);
      const next = prev.filter((t) => t.documentId !== documentId);
      setActiveTab((current) => {
        if (current !== documentId) return current;
        if (next.length === 0) return "vault";
        const fallbackIdx = Math.min(idx, next.length - 1);
        return next[fallbackIdx]?.documentId ?? "vault";
      });
      return next;
    });
  }, []);

  const bumpViewerRefresh = useCallback(() => {
    setViewerRefreshSignal((n) => n + 1);
  }, []);

  const syncOpenTabName = useCallback((documentId: number, fileName: string) => {
    setOpenTabs((prev) =>
      prev.map((t) => (t.documentId === documentId ? { ...t, fileName } : t)),
    );
  }, []);

  const handlePrintDocument = useCallback(
    async (documentId: number, fileName: string) => {
      try {
        const mode = await api.printDocument(documentId);
        if (mode === "webview_print") {
          if (activeTab !== documentId) {
            handleOpenDocumentTab(documentId, fileName);
            setTimeout(() => window.print(), 320);
          } else {
            window.print();
          }
        }
      } catch (err) {
        pushToast("error", `Drucken fehlgeschlagen: ${String(err)}`);
      }
    },
    [activeTab, handleOpenDocumentTab, pushToast],
  );

  const handleShareDocuments = useCallback(
    async (documentIds: number[], anchorEl: HTMLElement | null) => {
      if (documentIds.length === 0) return;
      const rect = anchorEl?.getBoundingClientRect();
      const anchorX = rect ? rect.left + rect.width / 2 : window.innerWidth / 2;
      const anchorY = rect ? rect.bottom + 4 : window.innerHeight / 2;
      try {
        await api.shareDocuments(documentIds, anchorX, anchorY);
      } catch (err) {
        pushToast("error", `Teilen fehlgeschlagen: ${String(err)}`);
      }
    },
    [pushToast],
  );

  const handleRevealInFinder = useCallback(
    async (documentId: number) => {
      try {
        await api.revealDocumentInFinder(documentId);
      } catch (err) {
        pushToast("error", `Finder konnte nicht geöffnet werden: ${String(err)}`);
      }
    },
    [pushToast],
  );

  // Keyboard shortcuts: Cmd+P (print), Cmd+W (close active document tab), Cmd/Ctrl+A, Escape
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (folderModal || showAiModal) return;

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "p") {
        if (activeTab !== "vault") {
          const tab = openTabs.find((t) => t.documentId === activeTab);
          if (tab) {
            e.preventDefault();
            handlePrintDocument(tab.documentId, tab.fileName);
          }
          return;
        }
        if (selectedDocDetail) {
          e.preventDefault();
          handlePrintDocument(selectedDocDetail.id, selectedDocDetail.file_name);
          return;
        }
      }

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "w" && activeTab !== "vault") {
        e.preventDefault();
        handleCloseDocumentTab(activeTab);
        return;
      }

      if (activeTab !== "vault") return;

      const target = e.target as HTMLElement | null;
      const isEditingField =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if (isEditingField) return;

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "a") {
        if (visibleDocuments.length > 0) {
          e.preventDefault();
          setSelectedDocIds(visibleDocuments.map((d) => d.id));
        }
      } else if (e.key === "Escape" && selectedDocIds.length > 0) {
        setSelectedDocIds([]);
        setLastClickedDocId(null);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    folderModal,
    showAiModal,
    activeTab,
    openTabs,
    selectedDocDetail,
    handlePrintDocument,
    handleCloseDocumentTab,
    visibleDocuments,
    selectedDocIds.length,
  ]);

  const refreshCore = useCallback(async () => {
    const [info, folderList, smartList, ruleList, tagList, secStatus] = await Promise.all([
      api.getVaultInfo(),
      api.listFolders(),
      api.listSmartFolders(),
      api.listSmartRules(),
      api.listTags(),
      api.getSecurityStatus(),
    ]);
    setVaultInfo(info);
    setFolders(folderList);
    setSmartFolders(smartList);
    setSmartRules(ruleList);
    setTags(tagList);
    setSecurityStatus(secStatus);
  }, []);

  const refreshContracts = useCallback(async () => {
    setLoadingContracts(true);
    try {
      const ov = await api.listContracts();
      setContractOverview(ov);
    } catch (err) {
      pushToast("error", `Verträge konnten nicht geladen werden: ${String(err)}`);
    } finally {
      setLoadingContracts(false);
    }
  }, [pushToast]);

  const refreshAiStatus = useCallback(async () => {
    try {
      const status = await api.checkAiStatus();
      setAiStatus(status);
    } catch (err) {
      pushToast("warning", `KI-Status konnte nicht geprüft werden: ${String(err)}`);
    }
  }, [pushToast]);

  const refreshDocuments = useCallback(async () => {
    setIsLoadingDocs(true);
    try {
      const statusArg = statusFilter === "all" ? null : statusFilter;
      const trimmedQuery = searchQuery.trim();
      const commonFilters = {
        statusFilter: statusArg,
        dateFrom: dateFrom.trim() || null,
        dateTo: dateTo.trim() || null,
        senderFilter: senderFilter.trim() || null,
      };

      if (activeView.kind === "chat") {
        return;
      } else if (activeView.kind === "contracts") {
        await refreshContracts();
      } else if (activeView.kind === "trash") {
        setSearchResults(null);
        setHybridResults(null);
        const list = await api.listTrashDocuments();
        setDocuments(list);
      } else if (activeView.kind === "smart") {
        setSearchResults(null);
        setHybridResults(null);
        const list = await api.listSmartFolderDocuments(activeView.smartFolderId);
        setDocuments(list);
      } else if (trimmedQuery.length > 0) {
        const searchParams = {
          query: trimmedQuery,
          folderId:
            !searchEverywhere && activeView.kind === "folder"
              ? activeView.folderId
              : null,
          inboxOnly: !searchEverywhere && activeView.kind === "inbox",
          dueOnly: !searchEverywhere && activeView.kind === "due",
          tagId:
            !searchEverywhere && activeView.kind === "tag"
              ? activeView.tagId
              : null,
          ...commonFilters,
        };
        if (hybridSearchEnabled) {
          const hits = await api.hybridSearchDocuments(searchParams);
          setHybridResults(hits);
          setSearchResults(null);
        } else {
          const hits = await api.searchDocuments(searchParams);
          setSearchResults(hits);
          setHybridResults(null);
        }
      } else {
        setSearchResults(null);
        setHybridResults(null);
        const list = await api.listDocuments({
          folderId: activeView.kind === "folder" ? activeView.folderId : null,
          inboxOnly: activeView.kind === "inbox",
          dueOnly: activeView.kind === "due",
          tagId: activeView.kind === "tag" ? activeView.tagId : null,
          ...commonFilters,
        });
        setDocuments(list);
      }
    } catch (err) {
      pushToast("error", `Dokumente konnten nicht geladen werden: ${String(err)}`);
    } finally {
      setIsLoadingDocs(false);
    }
  }, [
    activeView,
    hybridSearchEnabled,
    refreshContracts,
    searchEverywhere,
    searchQuery,
    statusFilter,
    dateFrom,
    dateTo,
    senderFilter,
    pushToast,
  ]);

  const refreshSelectedDetail = useCallback(async (docId: number | null) => {
    if (docId === null) {
      setSelectedDocDetail(null);
      return;
    }
    try {
      const detail = await api.getDocumentDetail(docId);
      setSelectedDocDetail(detail);
    } catch {
      setSelectedDocDetail(null);
    }
  }, []);

  // Initial load + listen to Hot-Folder auto-import events
  useEffect(() => {
    refreshCore().catch((err) =>
      pushToast("error", `Initialisierung fehlgeschlagen: ${String(err)}`),
    );
    refreshAiStatus();
  }, [refreshCore, refreshAiStatus, pushToast]);

  useEffect(() => {
    const unlisteners: (() => void)[] = [];
    let mounted = true;

    const register = async () => {
      try {
        const u1 = await listen<number>("docvault://hot-folder-imported", (event) => {
          const count = event.payload ?? 1;
          pushToast(
            "success",
            `${count} neues Dokument(e) automatisch aus dem Eingangsordner importiert.`,
          );
          refreshCore();
          refreshDocuments();
        });
        if (mounted) unlisteners.push(u1);
        else u1();

        const u2 = await listen<number>("docvault://sorter-imported", (event) => {
          const count = event.payload ?? 1;
          pushToast(
            "success",
            `${count} Dokument(e) über den Menüleisten-Sorter importiert.`,
          );
          refreshCore();
          refreshDocuments();
        });
        if (mounted) unlisteners.push(u2);
        else u2();

        const u3 = await listen<boolean>("docvault://vault-locked", () => {
          setOpenTabs([]);
          setActiveTab("vault");
          setSelectedDocIds([]);
          setSelectedDocDetail(null);
          refreshCore();
          refreshDocuments();
        });
        if (mounted) unlisteners.push(u3);
        else u3();
      } catch {
        // Ignore outside Tauri runtime
      }
    };

    register();
    return () => {
      mounted = false;
      for (const fn of unlisteners) fn();
    };
  }, [pushToast, refreshCore, refreshDocuments]);

  // Reload list on view/filter/search change (with light debounce for FTS5 typing)
  useEffect(() => {
    const delay = searchQuery.trim().length > 0 ? 140 : 0;
    const handle = setTimeout(() => {
      refreshDocuments();
    }, delay);
    return () => clearTimeout(handle);
  }, [refreshDocuments, searchQuery]);

  // Reload single inspector whenever exactly 1 doc is selected
  useEffect(() => {
    refreshSelectedDetail(singleSelectedDocId);
  }, [singleSelectedDocId, refreshSelectedDetail]);

  // Selection helpers
  const handleSelectSingleDocument = useCallback((id: number) => {
    setSelectedDocIds([id]);
    setLastClickedDocId(id);
  }, []);

  const handleToggleDocumentSelection = useCallback((id: number) => {
    setSelectedDocIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
    setLastClickedDocId(id);
  }, []);

  const handleSelectDocumentRange = useCallback(
    (targetId: number, orderedIds: number[]) => {
      if (lastClickedDocId === null) {
        setSelectedDocIds([targetId]);
        setLastClickedDocId(targetId);
        return;
      }
      const startIdx = orderedIds.indexOf(lastClickedDocId);
      const endIdx = orderedIds.indexOf(targetId);
      if (startIdx === -1 || endIdx === -1) {
        setSelectedDocIds([targetId]);
        setLastClickedDocId(targetId);
        return;
      }
      const [lo, hi] = startIdx <= endIdx ? [startIdx, endIdx] : [endIdx, startIdx];
      setSelectedDocIds(orderedIds.slice(lo, hi + 1));
    },
    [lastClickedDocId],
  );

  const summarizeImportReport = useCallback(
    (report: ImportReport) => {
      const parts: string[] = [];
      if (report.imported.length > 0) {
        parts.push(`${report.imported.length} importiert`);
      }
      if (report.duplicates.length > 0) {
        parts.push(`${report.duplicates.length} Duplikat(e) per SHA-256 übersprungen`);
      }
      if (report.ignored_images.length > 0) {
        parts.push(`${report.ignored_images.length} Bild(er) ignoriert`);
      }
      if (report.unsupported.length > 0) {
        parts.push(`${report.unsupported.length} nicht unterstützt`);
      }
      if (report.errors.length > 0) {
        parts.push(`${report.errors.length} Fehler`);
      }

      const kind: ToastMessage["kind"] =
        report.imported.length > 0
          ? "success"
          : report.errors.length > 0
            ? "error"
            : "warning";

      pushToast(kind, parts.length > 0 ? parts.join(" · ") : "Keine Dateien importiert.");
    },
    [pushToast],
  );

  const handleImportPaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      const targetFolderId =
        activeView.kind === "folder" ? activeView.folderId : null;
      try {
        const report = await api.importFiles(paths, targetFolderId);
        summarizeImportReport(report);
        await Promise.all([refreshCore(), refreshDocuments()]);
        if (report.imported.length > 0) {
          const importedIds = report.imported.map((d) => d.id);
          setSelectedDocIds(importedIds);
          setLastClickedDocId(importedIds[0]);
        }
      } catch (err) {
        pushToast("error", `Import fehlgeschlagen: ${String(err)}`);
      }
    },
    [activeView, refreshCore, refreshDocuments, summarizeImportReport, pushToast],
  );

  // Native Tauri v2 OS Drag & Drop listener (Finder / Explorer files)
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    try {
      getCurrentWebview()
        .onDragDropEvent((event) => {
          if (event.payload.type === "over" || event.payload.type === "enter") {
            setIsExternalDragOver(true);
          } else if (event.payload.type === "leave") {
            setIsExternalDragOver(false);
          } else if (event.payload.type === "drop") {
            setIsExternalDragOver(false);
            if (event.payload.paths.length > 0) {
              handleImportPaths(event.payload.paths);
            }
          }
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {
          // Running outside Tauri webview
        });
    } catch {
      // Ignore if Tauri runtime is unavailable
    }

    return () => {
      if (unlisten) unlisten();
    };
  }, [handleImportPaths]);

  const handleImportViaDialog = async () => {
    try {
      const paths = await api.pickFilesToImport();
      if (paths.length > 0) {
        await handleImportPaths(paths);
      }
    } catch (err) {
      pushToast("error", `Dateidialog fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleImportBrowserFiles = async (fileList: FileList) => {
    const targetFolderId =
      activeView.kind === "folder" ? activeView.folderId : null;
    const aggregated: ImportReport = {
      imported: [],
      duplicates: [],
      ignored_images: [],
      unsupported: [],
      errors: [],
    };

    for (const file of Array.from(fileList)) {
      try {
        const buffer = await file.arrayBuffer();
        const report = await api.importFileBytes(
          file.name,
          Array.from(new Uint8Array(buffer)),
          targetFolderId,
        );
        aggregated.imported.push(...report.imported);
        aggregated.duplicates.push(...report.duplicates);
        aggregated.ignored_images.push(...report.ignored_images);
        aggregated.unsupported.push(...report.unsupported);
        aggregated.errors.push(...report.errors);
      } catch (err) {
        aggregated.errors.push({
          file_name: file.name,
          reason: String(err),
          existing_document_id: null,
        });
      }
    }

    summarizeImportReport(aggregated);
    await Promise.all([refreshCore(), refreshDocuments()]);
    if (aggregated.imported.length > 0) {
      const ids = aggregated.imported.map((d) => d.id);
      setSelectedDocIds(ids);
      setLastClickedDocId(ids[0]);
    }
  };

  // Folder mutations
  const handleCreateFolder = async (
    parentId: number | null,
    name: string,
    description: string,
  ) => {
    const created = await api.createFolder(parentId, name, description);
    await refreshCore();
    setActiveView({ kind: "folder", folderId: created.id });
    pushToast("success", `Ordner '${created.name}' angelegt.`);
  };

  const handleUpdateFolder = async (
    id: number,
    name: string,
    description: string,
  ) => {
    const updated = await api.updateFolder(id, name, description);
    await Promise.all([
      refreshCore(),
      refreshDocuments(),
      refreshSelectedDetail(singleSelectedDocId),
    ]);
    pushToast("success", `Ordner '${updated.name}' aktualisiert.`);
  };

  const handleMoveFolder = async (id: number, newParentId: number | null) => {
    const moved = await api.moveFolder(id, newParentId);
    await Promise.all([
      refreshCore(),
      refreshDocuments(),
      refreshSelectedDetail(singleSelectedDocId),
    ]);
    pushToast("success", `Ordner '${moved.name}' verschoben.`);
  };

  const handleDeleteFolder = async (folder: FolderTreeNode) => {
    const confirmed = window.confirm(
      `Ordner '${folder.relativePath}' (inkl. eventueller Unterordner) löschen?\n\nEnthaltene Dokumente gehen NICHT verloren, sondern werden sicher in den Posteingang verschoben.`,
    );
    if (!confirmed) return;

    try {
      const movedCount = await api.deleteFolder(folder.id, true);
      if (activeView.kind === "folder" && activeView.folderId === folder.id) {
        setActiveView({ kind: "inbox" });
      }
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(singleSelectedDocId),
      ]);
      pushToast(
        "info",
        movedCount > 0
          ? `Ordner gelöscht. ${movedCount} Dokument(e) sicher in den Posteingang verschoben.`
          : `Ordner '${folder.name}' gelöscht.`,
      );
    } catch (err) {
      pushToast("error", String(err));
    }
  };

  // Single & Batch Document mutations
  const handleMoveDocument = async (
    documentId: number,
    targetFolderId: number | null,
  ) => {
    setIsInspectorBusy(true);
    try {
      const moved = await api.moveDocument(documentId, targetFolderId);
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(documentId),
      ]);
      bumpViewerRefresh();
      pushToast(
        "success",
        moved.folder_path
          ? `'${moved.file_name}' sicher nach '${moved.folder_path}' verschoben.`
          : `'${moved.file_name}' in den Posteingang verschoben.`,
      );
    } catch (err) {
      pushToast("error", `Verschieben fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleMoveDocumentsBatch = async (
    documentIds: number[],
    targetFolderId: number | null,
  ) => {
    if (documentIds.length === 0) return;
    if (documentIds.length === 1) {
      await handleMoveDocument(documentIds[0], targetFolderId);
      return;
    }

    setIsInspectorBusy(true);
    try {
      const res = await api.moveDocumentsBatch(documentIds, targetFolderId);
      await Promise.all([refreshCore(), refreshDocuments()]);
      if (res.failed.length > 0) {
        pushToast(
          "warning",
          `${res.succeeded.length} verschoben, ${res.failed.length} fehlgeschlagen.`,
        );
      } else {
        const targetLabel =
          res.succeeded[0]?.folder_path ?? "Posteingang (_inbox)";
        pushToast(
          "success",
          `${res.succeeded.length} Dokumente sicher nach '${targetLabel}' verschoben.`,
        );
      }
    } catch (err) {
      pushToast("error", `Verschieben fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleClassifyInbox = async () => {
    setIsClassifying(true);
    try {
      const res = await api.classifyInbox();
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(singleSelectedDocId),
      ]);
      if (res.processed === 0) {
        pushToast("info", "Keine neuen Dokumente im Status 'Inbox' vorhanden.");
      } else {
        const modeLabel =
          res.used_source === "ollama" ? "Ollama lokal" : "Regel-Fallback";
        pushToast(
          "success",
          `${res.processed} Dokument(e) geprüft (${modeLabel}). Vorschläge warten auf Freigabe.`,
        );
      }
    } catch (err) {
      pushToast("error", `KI-Prüfung fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsClassifying(false);
    }
  };

  const handleClassifySelected = async (documentIds: number[]) => {
    if (documentIds.length === 0) return;
    setIsClassifying(true);
    setIsInspectorBusy(true);
    try {
      const res = await api.classifyDocuments(documentIds);
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(singleSelectedDocId),
      ]);
      const modeLabel =
        res.used_source === "ollama" ? "Ollama lokal" : "Regel-Fallback";
      pushToast(
        "success",
        `${res.processed} ausgewählte Dokumente analysiert (${modeLabel}). Jetzt rechts prüfen & einsortieren.`,
      );
    } catch (err) {
      pushToast("error", `Sammel-Analyse fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsClassifying(false);
      setIsInspectorBusy(false);
    }
  };

  const handleClassifySingle = async (documentId: number) => {
    setIsInspectorBusy(true);
    try {
      const sug = await api.classifyDocument(documentId);
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(documentId),
      ]);
      bumpViewerRefresh();
      pushToast(
        "success",
        sug.suggested_folder_path
          ? `Vorschlag: '${sug.suggested_folder_path}' (${Math.round(sug.confidence * 100)} %)`
          : "Analyse abgeschlossen — kein eindeutiger Ordner gefunden.",
      );
    } catch (err) {
      pushToast("error", `Analyse fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleDecideSuggestion = async (
    suggestionId: number,
    decision: "accepted" | "overridden" | "ignored",
    overrideFolderId?: number,
    applyRename?: boolean,
    customFileName?: string | null,
  ) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.decideSuggestion(
        suggestionId,
        decision,
        overrideFolderId ?? null,
        applyRename ?? false,
        customFileName ?? null,
      );
      syncOpenTabName(updated.id, updated.file_name);
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(updated.id),
      ]);
      bumpViewerRefresh();
      if (decision === "accepted") {
        pushToast(
          "success",
          `Vorschlag angenommen: '${updated.file_name}' -> ${updated.folder_path ?? "Ordner"}.`,
        );
      } else if (decision === "overridden") {
        pushToast(
          "success",
          `Manuell einsortiert: '${updated.file_name}' -> ${updated.folder_path ?? "Ordner"}.`,
        );
      } else {
        pushToast(
          "info",
          "Vorschlag ignoriert. Dokument bleibt unverändert im Posteingang.",
        );
      }
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleRenameDocument = async (documentId: number, newName: string) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.renameDocument(documentId, newName);
      syncOpenTabName(updated.id, updated.file_name);
      if (singleSelectedDocId === updated.id) {
        setSelectedDocDetail(updated);
      }
      await refreshDocuments();
      bumpViewerRefresh();
      pushToast(
        "success",
        `Umbenannt in '${updated.file_name}' (auf Festplatte & in Datenbank aktualisiert).`,
      );
    } catch (err) {
      pushToast("error", `Umbenennen fehlgeschlagen: ${String(err)}`);
      throw err;
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleApplyBatchSuggestions = async (
    decisions: BatchSuggestionDecision[],
  ) => {
    if (decisions.length === 0) return;
    setIsInspectorBusy(true);
    try {
      const res = await api.applyBatchSuggestions(decisions);
      for (const doc of res.succeeded) {
        syncOpenTabName(doc.id, doc.file_name);
      }
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();

      const ignoredOnly = decisions.every((d) => d.decision === "ignored");
      if (res.failed.length > 0) {
        pushToast(
          "warning",
          `${res.succeeded.length} verarbeitet, ${res.failed.length} fehlgeschlagen.`,
        );
      } else if (ignoredOnly) {
        pushToast(
          "info",
          `${res.succeeded.length} Vorschläge ignoriert. Dateien bleiben im Posteingang.`,
        );
      } else {
        pushToast(
          "success",
          `${res.succeeded.length} Dokumente erfolgreich in ihre Zielordner einsortiert.`,
        );
      }
    } catch (err) {
      pushToast("error", `Sammel-Einsortierung fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleQuickSortSelectedSuggestions = async () => {
    const decisions: BatchSuggestionDecision[] = selectedDocuments
      .filter(
        (d) =>
          d.pending_suggestion !== null &&
          d.pending_suggestion.suggested_folder_id !== null,
      )
      .map((d) => ({
        suggestion_id: d.pending_suggestion!.id,
        decision: "accepted",
        override_folder_id: null,
      }));
    await handleApplyBatchSuggestions(decisions);
  };

  const handleSaveMetadata = async (
    documentId: number,
    docDate: string | null,
    dueDate: string | null,
    dueLabel: string | null,
    sender: string | null,
  ) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.updateDocumentMetadata(
        documentId,
        docDate,
        dueDate,
        dueLabel,
        sender,
      );
      setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast("success", "Metadaten & Frist gespeichert · FTS5-Index aktualisiert.");
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  // Tag & ZIP Export handlers
  const handleCreateTag = async (name: string) => {
    try {
      const created = await api.createTag(name, null);
      await refreshCore();
      pushToast("success", `Tag '${created.name}' angelegt.`);
    } catch (err) {
      pushToast("error", String(err));
      throw err;
    }
  };

  const handleDeleteTag = async (tag: Tag) => {
    const ok = window.confirm(`Tag '${tag.name}' löschen? (Dokumente bleiben erhalten.)`);
    if (!ok) return;
    try {
      await api.deleteTag(tag.id);
      if (activeView.kind === "tag" && activeView.tagId === tag.id) {
        setActiveView({ kind: "all" });
      }
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(singleSelectedDocId),
      ]);
      bumpViewerRefresh();
      pushToast("info", `Tag '${tag.name}' gelöscht.`);
    } catch (err) {
      pushToast("error", String(err));
    }
  };

  const handleUpdateDocumentTags = async (documentId: number, tagIds: number[]) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.setDocumentTags(documentId, tagIds);
      if (singleSelectedDocId === updated.id) {
        setSelectedDocDetail(updated);
      }
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
    } catch (err) {
      pushToast("error", `Tags konnten nicht gespeichert werden: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleCreateAndAssignTag = async (documentId: number, tagName: string) => {
    setIsInspectorBusy(true);
    try {
      const tag = await api.createTag(tagName, null);
      const current = await api.getDocumentDetail(documentId);
      const nextIds = Array.from(new Set([...current.tags.map((t) => t.id), tag.id]));
      const updated = await api.setDocumentTags(documentId, nextIds);
      if (singleSelectedDocId === updated.id) {
        setSelectedDocDetail(updated);
      }
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast("success", `Tag '${tag.name}' zugewiesen.`);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleAddTagToBatch = async (documentIds: number[], tagId: number) => {
    setIsInspectorBusy(true);
    try {
      await api.addTagToDocuments(documentIds, tagId);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast("success", `Tag zu ${documentIds.length} Dokumenten hinzugefügt.`);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleExportZip = async (documentIds: number[], defaultFileName: string) => {
    if (documentIds.length === 0) return;
    try {
      const savePath = await api.pickZipSavePath(defaultFileName);
      if (!savePath) return;
      const count = await api.exportDocumentsZip(documentIds, savePath);
      pushToast("success", `${count} Dokument(e) als ZIP exportiert.`);
    } catch (err) {
      pushToast("error", `ZIP-Export fehlgeschlagen: ${String(err)}`);
    }
  };

  // Native Apple PDFKit editing handlers
  const handleRotatePdfPage = async (
    documentId: number,
    pageNumber: number,
    degrees: number,
  ) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.rotatePdfPage(documentId, pageNumber, degrees);
      if (singleSelectedDocId === updated.id) {
        setSelectedDocDetail(updated);
      }
      await refreshDocuments();
      bumpViewerRefresh();
      pushToast("success", `Seite ${pageNumber} um ${degrees}° gedreht & gespeichert.`);
    } catch (err) {
      pushToast("error", `PDF drehen fehlgeschlagen: ${String(err)}`);
      throw err;
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleDeletePdfPage = async (documentId: number, pageNumber: number) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.deletePdfPage(documentId, pageNumber);
      if (singleSelectedDocId === updated.id) {
        setSelectedDocDetail(updated);
      }
      await refreshDocuments();
      bumpViewerRefresh();
      pushToast("info", `Seite ${pageNumber} entfernt & FTS5-Index aktualisiert.`);
    } catch (err) {
      pushToast("error", `Seite entfernen fehlgeschlagen: ${String(err)}`);
      throw err;
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleMergePdfs = async (documentIds: number[], mergedFileName: string) => {
    setIsInspectorBusy(true);
    try {
      const targetFolderId =
        activeView.kind === "folder" ? activeView.folderId : null;
      const created = await api.mergePdfDocuments(
        documentIds,
        mergedFileName,
        targetFolderId,
      );
      await Promise.all([refreshCore(), refreshDocuments()]);
      setSelectedDocIds([created.id]);
      setLastClickedDocId(created.id);
      pushToast("success", `Neues kombiniertes PDF '${created.file_name}' erstellt.`);
    } catch (err) {
      pushToast("error", `PDFs zusammenfügen fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleReextractText = async (documentId: number) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.reextractDocumentText(documentId);
      setSelectedDocDetail(updated);
      await refreshDocuments();
      bumpViewerRefresh();
      pushToast(
        updated.extracted_text.trim().length > 0 ? "success" : "warning",
        updated.extracted_text.trim().length > 0
          ? `Text erfolgreich ausgelesen (${updated.extracted_text.length.toLocaleString("de-DE")} Zeichen) & FTS5 aktualisiert.`
          : "Kein Text im Dokument erkannt.",
      );
    } catch (err) {
      pushToast("error", `OCR / Textextraktion fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleDeleteDocument = async (documentId: number) => {
    setIsInspectorBusy(true);
    try {
      await api.deleteDocument(documentId);
      setSelectedDocIds((prev) => prev.filter((id) => id !== documentId));
      handleCloseDocumentTab(documentId);
      setSelectedDocDetail(null);
      await Promise.all([refreshCore(), refreshDocuments()]);
      setLastDeletedUndo({ ids: [documentId], label: "1 Dokument" });
      pushToast("info", "In den Papierkorb verschoben.", {
        label: "Rückgängig (⌘Z)",
        onClick: () => {
          handleRestoreDocumentsBatch([documentId]);
        },
      });
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleDeleteBatch = async (documentIds: number[]) => {
    if (documentIds.length === 0) return;
    setIsInspectorBusy(true);
    try {
      const deleted = await api.deleteDocumentsBatch(documentIds);
      const deletedSet = new Set(documentIds);
      setOpenTabs((prev) => prev.filter((t) => !deletedSet.has(t.documentId)));
      setActiveTab((cur) => (typeof cur === "number" && deletedSet.has(cur) ? "vault" : cur));
      setSelectedDocIds([]);
      setSelectedDocDetail(null);
      await Promise.all([refreshCore(), refreshDocuments()]);
      const idsCopy = [...documentIds];
      setLastDeletedUndo({ ids: idsCopy, label: `${deleted} Dokumente` });
      pushToast("info", `${deleted} Dokumente in den Papierkorb verschoben.`, {
        label: "Rückgängig (⌘Z)",
        onClick: () => {
          handleRestoreDocumentsBatch(idsCopy);
        },
      });
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleRestoreDocument = async (documentId: number) => {
    setIsInspectorBusy(true);
    try {
      const restored = await api.restoreDocument(documentId);
      setLastDeletedUndo(null);
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(singleSelectedDocId),
      ]);
      bumpViewerRefresh();
      pushToast("success", `'${restored.file_name}' wiederhergestellt.`);
    } catch (err) {
      pushToast("error", `Wiederherstellen fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleRestoreDocumentsBatch = useCallback(
    async (documentIds: number[]) => {
      if (documentIds.length === 0) return;
      setIsInspectorBusy(true);
      try {
        const res = await api.restoreDocumentsBatch(documentIds);
        setLastDeletedUndo(null);
        await Promise.all([refreshCore(), refreshDocuments()]);
        bumpViewerRefresh();
        pushToast(
          "success",
          `${res.succeeded.length} Dokument(e) aus dem Papierkorb wiederhergestellt.`,
        );
      } catch (err) {
        pushToast("error", `Wiederherstellen fehlgeschlagen: ${String(err)}`);
      } finally {
        setIsInspectorBusy(false);
      }
    },
    [bumpViewerRefresh, pushToast, refreshCore, refreshDocuments],
  );

  const handlePurgeDocument = async (documentId: number) => {
    const ok = window.confirm(
      "Dieses Dokument endgültig von der Festplatte und aus der Datenbank entfernen? Dies kann nicht rückgängig gemacht werden.",
    );
    if (!ok) return;
    setIsInspectorBusy(true);
    try {
      await api.purgeDocument(documentId);
      setSelectedDocIds((prev) => prev.filter((id) => id !== documentId));
      handleCloseDocumentTab(documentId);
      setSelectedDocDetail(null);
      await Promise.all([refreshCore(), refreshDocuments()]);
      pushToast("info", "Dokument endgültig gelöscht.");
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleEmptyTrash = async () => {
    const ok = window.confirm(
      "Alle Dokumente im Papierkorb endgültig von der Festplatte löschen? Dies kann nicht rückgängig gemacht werden.",
    );
    if (!ok) return;
    setIsInspectorBusy(true);
    try {
      const count = await api.emptyTrash();
      setSelectedDocIds([]);
      setSelectedDocDetail(null);
      setLastDeletedUndo(null);
      await Promise.all([refreshCore(), refreshDocuments()]);
      pushToast("info", `Papierkorb geleert (${count} Dokument(e) endgültig entfernt).`);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  // Paket 1: Action Done, ICS Calendar Export, PDF Split, Notes, Links, ASN & Smart Folders
  const handleMarkActionDone = async (documentId: number) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.markDocumentActionDone(documentId);
      if (singleSelectedDocId === updated.id) setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast("success", "Handlungsbedarf als erledigt markiert.");
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleExportDeadlineIcs = async (documentId: number) => {
    try {
      await api.exportDeadlineIcs(documentId, true);
      pushToast("success", "Frist als .ics an Apple Kalender übergeben.");
    } catch (err) {
      pushToast("error", `Kalender-Export fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleSplitPdfDocument = async (
    documentId: number,
    splitAfterPage: number,
  ) => {
    setIsInspectorBusy(true);
    try {
      const created = await api.splitPdfDocument(documentId, splitAfterPage);
      await Promise.all([refreshCore(), refreshDocuments()]);
      pushToast(
        "success",
        `PDF nach Seite ${splitAfterPage} getrennt: ${created.map((c) => c.file_name).join(" & ")}.`,
      );
      if (created[0]) {
        handleOpenDocumentTab(created[0].id, created[0].file_name);
      }
    } catch (err) {
      pushToast("error", `PDF trennen fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleAssignNextAsn = async (documentId: number) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.assignNextAsn(documentId);
      if (singleSelectedDocId === updated.id) setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast("success", `Archiv-Nr. ${formatAsn(updated.asn)} zugewiesen.`);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleSetDocumentAsn = async (documentId: number, asn: number | null) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.setDocumentAsn(documentId, asn);
      if (singleSelectedDocId === updated.id) setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast(
        "success",
        asn !== null
          ? `Archiv-Nr. auf ${formatAsn(updated.asn)} gesetzt.`
          : "Archiv-Nr. entfernt.",
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleAddDocumentNote = async (documentId: number, content: string) => {
    setIsInspectorBusy(true);
    try {
      await api.addDocumentNote(documentId, content);
      await refreshSelectedDetail(documentId);
      bumpViewerRefresh();
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleDeleteDocumentNote = async (documentId: number, noteId: number) => {
    setIsInspectorBusy(true);
    try {
      await api.deleteDocumentNote(noteId);
      await refreshSelectedDetail(documentId);
      bumpViewerRefresh();
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleLinkDocuments = async (
    sourceId: number,
    targetId: number,
    relationLabel: string,
  ) => {
    setIsInspectorBusy(true);
    try {
      await api.linkDocuments(sourceId, targetId, relationLabel);
      await refreshSelectedDetail(sourceId);
      bumpViewerRefresh();
      pushToast("success", "Dokumente verknüpft.");
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleUnlinkDocument = async (documentId: number, linkId: number) => {
    setIsInspectorBusy(true);
    try {
      await api.unlinkDocuments(linkId);
      await refreshSelectedDetail(documentId);
      bumpViewerRefresh();
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleSaveSmartFolder = async (name: string, filter: SmartFolderFilter) => {
    try {
      const created = await api.createSmartFolder(name, filter);
      await refreshCore();
      setActiveView({ kind: "smart", smartFolderId: created.id });
      pushToast("success", `Gespeicherte Ansicht '${created.name}' angelegt.`);
    } catch (err) {
      pushToast("error", String(err));
    }
  };

  const handleDeleteSmartFolder = async (sf: SmartFolder) => {
    const ok = window.confirm(`Gespeicherte Ansicht '${sf.name}' löschen? (Dokumente bleiben erhalten.)`);
    if (!ok) return;
    try {
      await api.deleteSmartFolder(sf.id);
      if (activeView.kind === "smart" && activeView.smartFolderId === sf.id) {
        setActiveView({ kind: "all" });
      }
      await refreshCore();
      pushToast("info", `Ansicht '${sf.name}' entfernt.`);
    } catch (err) {
      pushToast("error", String(err));
    }
  };

  // =========================================================================
  // Paket 2 Handlers: Finance, GiroCode, Tax CSV, Contracts, Smart Rules, RAG, Vision
  // =========================================================================

  const handleImportPhotosAsPdf = async () => {
    try {
      const paths = await api.pickPhotosToScan();
      if (paths.length === 0) return;
      const targetFolderId =
        activeView.kind === "folder" ? activeView.folderId : null;
      const report = await api.importPhotoAsPdf(paths, targetFolderId);
      summarizeImportReport(report);
      await Promise.all([refreshCore(), refreshDocuments()]);
      if (report.imported[0]) {
        setSelectedDocIds([report.imported[0].id]);
        setLastClickedDocId(report.imported[0].id);
      }
    } catch (err) {
      pushToast("error", `Beleg-Foto Import fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleVisionAnalyze = async (documentId: number) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.visionAnalyzeDocument(documentId);
      if (singleSelectedDocId === updated.id) setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast(
        "success",
        "Vision-Scan mit lokalem gemma3:4b abgeschlossen — Text, Rechnungs- & Vertragsdaten aktualisiert.",
      );
    } catch (err) {
      pushToast("error", `Vision-Scan fehlgeschlagen: ${String(err)}`);
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleSaveFinance = async (params: {
    documentId: number;
    invoiceAmount: number | null;
    invoiceVatAmount: number | null;
    invoiceIban: string | null;
    invoiceBic: string | null;
    invoiceRecipient: string | null;
    invoiceReference: string | null;
    invoiceNumber: string | null;
    paymentStatus: "none" | "unpaid" | "paid";
  }) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.updateDocumentFinance(params);
      if (singleSelectedDocId === updated.id) setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast("success", "Rechnungsdaten gespeichert (IBAN per MOD-97 geprüft).");
    } catch (err) {
      pushToast("error", String(err));
      throw err;
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleSetPaymentStatus = async (
    documentId: number,
    paymentStatus: "none" | "unpaid" | "paid",
  ) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.setPaymentStatus(documentId, paymentStatus);
      if (singleSelectedDocId === updated.id) setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast(
        "success",
        paymentStatus === "paid"
          ? "Rechnung als bezahlt markiert."
          : "Rechnung als offen markiert.",
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleSaveContract = async (params: {
    documentId: number;
    isContract: boolean;
    contractStart: string | null;
    contractEnd: string | null;
    noticePeriodDays: number | null;
    autoRenewalMonths: number | null;
    contractMonthlyCost: number | null;
  }) => {
    setIsInspectorBusy(true);
    try {
      const updated = await api.updateDocumentContract(params);
      if (singleSelectedDocId === updated.id) setSelectedDocDetail(updated);
      await Promise.all([refreshCore(), refreshDocuments()]);
      bumpViewerRefresh();
      pushToast(
        "success",
        updated.cancel_by_date
          ? `Vertrag gespeichert · Spätestes Kündigungsdatum: ${updated.cancel_by_date}.`
          : "Vertragsdaten aktualisiert.",
      );
    } catch (err) {
      pushToast("error", String(err));
      throw err;
    } finally {
      setIsInspectorBusy(false);
    }
  };

  const handleExportTaxBundle = async (
    documentIds: number[],
    defaultFileName: string,
  ) => {
    if (documentIds.length === 0) return;
    try {
      const savePath = await api.pickZipSavePath(defaultFileName);
      if (!savePath) return;
      const report = await api.exportTaxBundleZip(documentIds, savePath);
      pushToast(
        "success",
        `Steuer-Paket erstellt: ${report.files_exported} Belege + Steuer_Summenliste.csv (Summe: ${formatEuro(report.total_amount)}).`,
      );
    } catch (err) {
      pushToast("error", `Steuer-Export fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleCreateRuleFromDoc = (doc: DocumentDetail) => {
    setRulePrefill({
      name: doc.sender ? `${doc.sender} Auto-Ablage` : `Regel für ${doc.file_name}`,
      enabled: true,
      match_mode: "all",
      match_sender: doc.sender ?? "",
      match_text: doc.sender ? "" : doc.file_name.split(".")[0] ?? "",
      target_folder_id: doc.folder_id,
      set_sender: doc.sender ?? "",
      add_tag_ids: doc.tags.map((t) => t.id),
      assign_asn: doc.asn !== null,
    });
    setShowSmartRulesModal(true);
  };

  const handleRunSmartRulesOnInbox = async () => {
    try {
      const rep = await api.runSmartRulesOnInbox();
      await Promise.all([refreshCore(), refreshDocuments()]);
      pushToast(
        rep.matched > 0 ? "success" : "info",
        rep.matched > 0
          ? `Smart Rules: ${rep.matched} von ${rep.evaluated} Posteingang-Dokument(en) in Millisekunden einsortiert.`
          : `Smart Rules geprüft (${rep.evaluated} Dokumente) — keine passenden Treffer.`,
      );
    } catch (err) {
      pushToast("error", String(err));
    }
  };

  const handleRebuildSemanticIndex = async () => {
    try {
      const rep = await api.rebuildSemanticIndex(false);
      await refreshCore();
      pushToast(
        "success",
        `Semantik-Index bereit: ${rep.indexed} neu indexiert, ${rep.skipped} unverändert (${rep.model}).`,
      );
    } catch (err) {
      pushToast("error", `Semantik-Index fehlgeschlagen: ${String(err)}`);
    }
  };

  const handleCheckDeadlines = async () => {
    try {
      const rep = await api.checkAndNotifyDeadlines(true);
      if (rep.alerts.length === 0) {
        pushToast("info", "Keine dringenden Kündigungs- oder Zahlungsfristen in nächster Zeit.");
      } else {
        pushToast(
          "warning",
          `${rep.alerts.length} anstehende Frist(en) gefunden${
            rep.notification_sent ? " (macOS-Benachrichtigung gesendet)" : ""
          }.`,
        );
      }
    } catch (err) {
      pushToast("error", String(err));
    }
  };

  // =========================================================================
  // Paket 3 Handlers: Touch ID Vault Lock, Secret Folders, Redaction,
  // Compression, Clipboard, Apple Mail & Sorter Window
  // =========================================================================

  const handleLockVault = useCallback(async () => {
    try {
      const sec = await api.lockVault();
      setSecurityStatus(sec);
      setOpenTabs([]);
      setActiveTab("vault");
      setSelectedDocIds([]);
      setSelectedDocDetail(null);
      await Promise.all([refreshCore(), refreshDocuments()]);
      pushToast("info", "DocVault-Tresor & Secret-Ordner gesperrt.");
    } catch (err) {
      pushToast("error", `Sperren fehlgeschlagen: ${String(err)}`);
    }
  }, [pushToast, refreshCore, refreshDocuments]);

  const handleToggleVaultLock = async (enabled: boolean) => {
    const sec = await api.setVaultLockEnabled(enabled);
    setSecurityStatus(sec);
    pushToast(
      "success",
      enabled
        ? "Touch ID Tresor-Sperre beim App-Start aktiviert."
        : "Tresor-Sperre beim App-Start deaktiviert.",
    );
  };

  const handleUnlockTouchId = async () => {
    const sec = await api.unlockWithTouchId(
      "DocVault-Tresor & AES-256-GCM Secret-Ordner entsperren",
      true,
      true,
    );
    setSecurityStatus(sec);
    await Promise.all([refreshCore(), refreshDocuments()]);
    pushToast("success", "DocVault per Touch ID entsperrt.");
  };

  const handleUnlockSecrets = async () => {
    try {
      const sec = await api.unlockWithTouchId(
        "Verschlüsselte Secret-Ordner in DocVault entsperren",
        true,
        true,
      );
      setSecurityStatus(sec);
      await Promise.all([refreshCore(), refreshDocuments()]);
      pushToast("success", "Secret-Ordner per Touch ID entsperrt.");
    } catch (err) {
      pushToast("warning", String(err));
    }
  };

  const handleUnlockPin = async (pin: string) => {
    const sec = await api.unlockWithPin(pin);
    setSecurityStatus(sec);
    await Promise.all([refreshCore(), refreshDocuments()]);
    pushToast("success", "DocVault per Tresor-PIN entsperrt.");
  };

  const handleSetSecretPin = async (pin: string | null) => {
    const sec = await api.setSecretPin(pin);
    setSecurityStatus(sec);
    pushToast(
      "success",
      pin ? "Tresor-PIN sicher gespeichert." : "Tresor-PIN entfernt.",
    );
  };

  const handleToggleFolderSecret = async (folder: FolderTreeNode) => {
    const nextSecret = !folder.is_secret;
    const confirmed = window.confirm(
      nextSecret
        ? `Ordner '${folder.relativePath}' als verschlüsselten Secret-Ordner schützen?\n\nAlle Dateien darin (und in Unterordnern) werden lokal mit AES-256-GCM verschlüsselt und im gesperrten Zustand ausgeblendet.`
        : `AES-256-GCM Schutz für '${folder.relativePath}' aufheben und Dateien wieder regulär auf der Platte speichern?`,
    );
    if (!confirmed) return;

    try {
      await api.setFolderSecret(folder.id, nextSecret);
      await Promise.all([
        refreshCore(),
        refreshDocuments(),
        refreshSelectedDetail(singleSelectedDocId),
      ]);
      bumpViewerRefresh();
      pushToast(
        "success",
        nextSecret
          ? `'${folder.name}' mit AES-256-GCM verschlüsselt & geschützt.`
          : `Verschlüsselung für '${folder.name}' aufgehoben.`,
      );
    } catch (err) {
      pushToast("error", String(err));
    }
  };

  const handleImportFromClipboard = async () => {
    try {
      const targetFolderId =
        activeView.kind === "folder" ? activeView.folderId : null;
      const report = await api.importFromClipboard(targetFolderId);
      summarizeImportReport(report);
      await Promise.all([refreshCore(), refreshDocuments()]);
      if (report.imported[0]) {
        setSelectedDocIds([report.imported[0].id]);
        setLastClickedDocId(report.imported[0].id);
      }
    } catch (err) {
      pushToast("warning", String(err));
    }
  };

  const handleImportFromAppleMail = async () => {
    const mailboxInput = window.prompt(
      "Apple Mail lokal importieren:\n\n• Leer lassen = Aktuell in Apple Mail markierte E-Mail(s) inkl. Anhänge\n• Oder Postfach-Name eingeben (z. B. 'DocVault-Inbox')",
      "",
    );
    if (mailboxInput === null) return;
    const mailboxName = mailboxInput.trim() ? mailboxInput.trim() : null;
    try {
      const targetFolderId =
        activeView.kind === "folder" ? activeView.folderId : null;
      const report = await api.importFromAppleMail(mailboxName, targetFolderId);
      summarizeImportReport(report);
      await Promise.all([refreshCore(), refreshDocuments()]);
      if (report.imported[0]) {
        setSelectedDocIds([report.imported[0].id]);
        setLastClickedDocId(report.imported[0].id);
      }
    } catch (err) {
      pushToast("warning", String(err));
    }
  };

  const handleToggleSorter = async () => {
    try {
      await api.toggleSorterWindow();
    } catch (err) {
      pushToast("error", `Sorter-Fenster fehlgeschlagen: ${String(err)}`);
    }
  };

  const handlePdfRedacted = async (res: RedactPdfResult) => {
    await Promise.all([
      refreshCore(),
      refreshDocuments(),
      refreshSelectedDetail(res.document.id),
    ]);
    bumpViewerRefresh();
    if (res.created_copy) {
      handleOpenDocumentTab(res.document.id, res.document.file_name);
    }
    pushToast(
      "success",
      `PDF echt geschwärzt (${res.redacted_regions} Bereich(e) aus Text-Layer entfernt): ${res.document.file_name}`,
    );
  };

  const handlePdfCompressed = async (res: CompressPdfResult) => {
    await Promise.all([
      refreshCore(),
      refreshDocuments(),
      refreshSelectedDetail(res.document.id),
    ]);
    bumpViewerRefresh();
    if (res.created_copy) {
      handleOpenDocumentTab(res.document.id, res.document.file_name);
    }
    pushToast(
      "success",
      `PDF komprimiert: ${formatBytes(res.old_size)} → ${formatBytes(res.new_size)} (${res.saved_percent >= 0 ? `-${res.saved_percent} %` : "optimiert"}).`,
    );
  };

  // Global Cmd+K (Command Palette), Cmd+Shift+L (Lock Vault) & Cmd+Z (Undo Trash Soft-Delete)
  useEffect(() => {
    const onGlobalKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "\\") {
        e.preventDefault();
        setSidebarOpen((v) => !v);
        return;
      }

      if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === "l") {
        e.preventDefault();
        handleLockVault();
        return;
      }

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setShowCommandPalette((v) => !v);
        return;
      }

      if (
        (e.metaKey || e.ctrlKey) &&
        !e.shiftKey &&
        e.key.toLowerCase() === "z" &&
        lastDeletedUndo &&
        !showCommandPalette &&
        !folderModal &&
        !showAiModal
      ) {
        const target = e.target as HTMLElement | null;
        const isEditing =
          target &&
          (target.tagName === "INPUT" ||
            target.tagName === "TEXTAREA" ||
            target.tagName === "SELECT" ||
            target.isContentEditable);
        if (!isEditing) {
          e.preventDefault();
          handleRestoreDocumentsBatch(lastDeletedUndo.ids);
        }
      }
    };
    window.addEventListener("keydown", onGlobalKey);
    return () => window.removeEventListener("keydown", onGlobalKey);
  }, [
    lastDeletedUndo,
    showCommandPalette,
    folderModal,
    showAiModal,
    handleRestoreDocumentsBatch,
    handleLockVault,
  ]);

  const handleSeedDemo = async () => {
    try {
      const report = await api.seedDemoData();
      await Promise.all([refreshCore(), refreshDocuments()]);
      setActiveView({ kind: "inbox" });
      if (report.imported.length > 0) {
        const ids = report.imported.map((d) => d.id);
        setSelectedDocIds(ids);
        setLastClickedDocId(ids[0]);
      }
      pushToast(
        "success",
        `Demo-Ordnerstruktur & ${report.imported.length} Beispieldokument(e) im Posteingang angelegt.`,
      );
    } catch (err) {
      pushToast("error", `Demo-Daten fehlgeschlagen: ${String(err)}`);
    }
  };

  return (
    <div className="app-shell">
      {/* Minimalist, Uncluttered Topbar */}
      <header className="topbar">
        <div className="topbar-left">
          {activeTab === "vault" && (
            <button
              type="button"
              className="icon-btn sidebar-toggle-btn"
              onClick={() => setSidebarOpen((v) => !v)}
              title={
                sidebarOpen
                  ? `Seitenleistenmenü ausblenden (${MOD_KEY}\\)`
                  : `Seitenleistenmenü einblenden (${MOD_KEY}\\)`
              }
              aria-label="Seitenleistenmenü umschalten"
            >
              {sidebarOpen ? <PanelLeftClose size={17} /> : <PanelLeft size={17} />}
            </button>
          )}

          <div
            className="brand brand-clickable"
            onClick={() => setActiveTab("vault")}
            title="Zur Tresor-Übersicht wechseln"
          >
            <span className="brand-mark">
              <FolderLock size={16} />
            </span>
            <span className="brand-name">DocVault</span>
          </div>

          {openTabs.length > 0 && (
            <nav className="focus-tabs" aria-label="Geöffnete Dokumente">
              <button
                type="button"
                className={`focus-tab focus-tab-home ${activeTab === "vault" ? "active" : ""}`}
                onClick={() => setActiveTab("vault")}
              >
                <LayoutGrid size={13} />
                <span>Tresor</span>
              </button>

              <span className="focus-tab-sep" />

              {openTabs.map((tab) => {
                const isActive = activeTab === tab.documentId;
                return (
                  <div
                    key={tab.documentId}
                    className={`focus-tab ${isActive ? "active" : ""}`}
                    onClick={() => setActiveTab(tab.documentId)}
                    onMouseDown={(e) => {
                      if (e.button === 1) {
                        e.preventDefault();
                        handleCloseDocumentTab(tab.documentId);
                      }
                    }}
                    title={tab.fileName}
                    role="tab"
                    aria-selected={isActive}
                    tabIndex={0}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        setActiveTab(tab.documentId);
                      }
                    }}
                  >
                    <FileText size={13} className="focus-tab-icon" />
                    <span className="focus-tab-label">{tab.fileName}</span>
                    <button
                      type="button"
                      className="focus-tab-close"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleCloseDocumentTab(tab.documentId);
                      }}
                      title="Tab schließen"
                      aria-label={`${tab.fileName} schließen`}
                    >
                      <X size={12} />
                    </button>
                  </div>
                );
              })}
            </nav>
          )}
        </div>

        <div className="topbar-right">
          {vaultInfo && vaultInfo.total_folders === 0 && (
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={handleSeedDemo}
            >
              <Sparkles size={14} />
              <span>Demo-Daten</span>
            </button>
          )}

          <button
            type="button"
            className="cmd-k-trigger"
            onClick={() => setShowCommandPalette(true)}
            title={`Schnellsuche & Befehle öffnen (${MOD_KEY}K)`}
          >
            <Command size={13} />
            <span>Suchen & Befehle</span>
            <kbd>{MOD_KEY}K</kbd>
          </button>

          <button
            type="button"
            className={`design-trigger-pill ${showDesignStudio ? "active" : ""}`}
            onClick={() => setShowDesignStudio((v) => !v)}
            title="Design-Studio öffnen — Farb-Welten & Styling-Varianten live umschalten"
          >
            <span
              className="design-trigger-dot"
              style={{ background: activePaletteMeta.preview[3] }}
            />
            <Palette size={14} />
            <span>{activeStyleMeta.name}</span>
          </button>
        </div>
      </header>

      {/* Spacious Workspace: Contextual Right Inspector only opens when document(s) are selected! */}
      {activeTab === "vault" ? (
        <main
          className={`workspace-grid ${
            !sidebarOpen ? "sidebar-collapsed" : ""
          } ${
            activeView.kind === "chat"
              ? "workspace-chat-mode"
              : selectedDocuments.length >= 2 || selectedDocDetail !== null
                ? "inspector-open"
                : "inspector-closed"
          }`}
        >
          {sidebarOpen && (
            <FolderTree
              tree={folderTree}
              smartFolders={smartFolders}
              tags={tags}
              activeView={activeView}
              vaultInfo={vaultInfo}
              aiStatus={aiStatus}
              securityStatus={securityStatus}
              design={design}
              onSelectView={(v) => {
                if (
                  v.kind === "folder" &&
                  securityStatus &&
                  !securityStatus.secret_unlocked
                ) {
                  const target = flatFolders.find((f) => f.id === v.folderId);
                  if (target?.is_secret) {
                    handleUnlockSecrets().then(() => {
                      setActiveView(v);
                      setStatusFilter("all");
                      setSelectedDocIds([]);
                      setLastClickedDocId(null);
                    });
                    return;
                  }
                }
                setActiveView(v);
                setStatusFilter("all");
                setSelectedDocIds([]);
                setLastClickedDocId(null);
              }}
              onOpenSmartRules={() => {
                setRulePrefill(null);
                setShowSmartRulesModal(true);
              }}
              onUnlockSecrets={handleUnlockSecrets}
              onLockVault={handleLockVault}
              onToggleFolderSecret={handleToggleFolderSecret}
              onCreateFolder={(parentId) => setFolderModal({ kind: "create", parentId })}
              onEditFolder={(folder) => setFolderModal({ kind: "edit", folder })}
              onMoveFolder={(folder) => setFolderModal({ kind: "move", folder })}
              onDeleteFolder={handleDeleteFolder}
              onDeleteSmartFolder={handleDeleteSmartFolder}
              onCreateTag={handleCreateTag}
              onDeleteTag={handleDeleteTag}
              onDropDocumentsOnFolder={handleMoveDocumentsBatch}
              onSeedDemo={handleSeedDemo}
              onImportViaDialog={handleImportViaDialog}
              onImportPhotosAsPdf={handleImportPhotosAsPdf}
              onImportFromAppleMail={handleImportFromAppleMail}
              onImportFromClipboard={handleImportFromClipboard}
              onToggleSorter={handleToggleSorter}
              onOpenSettings={() => setShowAiModal(true)}
              onOpenDesignStudio={() => setShowDesignStudio(true)}
            />
          )}

          {activeView.kind === "chat" ? (
            <ArchiveChatView
              flatFolders={flatFolders}
              tags={tags}
              vaultInfo={vaultInfo}
              onOpenDocument={handleOpenDocumentTab}
              onRebuildIndex={handleRebuildSemanticIndex}
            />
          ) : activeView.kind === "contracts" ? (
            <ContractsView
              overview={contractOverview}
              loading={loadingContracts}
              onRefresh={refreshContracts}
              onCheckNotifications={handleCheckDeadlines}
              onOpenDocument={handleOpenDocumentTab}
              onSelectDocument={handleSelectSingleDocument}
              onExportDeadlineIcs={handleExportDeadlineIcs}
              onExportTaxBundle={handleExportTaxBundle}
            />
          ) : (
            <DocumentList
              activeView={activeView}
              activeFolder={activeFolder}
              activeTag={activeTag}
              activeSmartFolder={activeSmartFolder}
              documents={documents}
              searchResults={searchResults}
              hybridResults={hybridResults}
              hybridSearchEnabled={hybridSearchEnabled}
              searchQuery={searchQuery}
              searchEverywhere={searchEverywhere}
              statusFilter={statusFilter}
              dateFrom={dateFrom}
              dateTo={dateTo}
              senderFilter={senderFilter}
              selectedDocumentIds={selectedDocIds}
              isExternalDragOver={isExternalDragOver}
              isClassifying={isClassifying}
              isLoading={isLoadingDocs}
              inboxCount={vaultInfo?.inbox_count ?? 0}
              onSearchChange={setSearchQuery}
              onToggleHybridSearch={() => setHybridSearchEnabled((v) => !v)}
              onToggleSearchEverywhere={() => setSearchEverywhere((v) => !v)}
              onStatusFilterChange={setStatusFilter}
              onDateFromChange={setDateFrom}
              onDateToChange={setDateTo}
              onSenderFilterChange={setSenderFilter}
              onResetExtraFilters={() => {
                setDateFrom("");
                setDateTo("");
                setSenderFilter("");
              }}
              onSaveSmartFolder={handleSaveSmartFolder}
              onExportVisibleZip={handleExportZip}
              onExportTaxBundle={handleExportTaxBundle}
              onSelectSingleDocument={handleSelectSingleDocument}
              onToggleDocumentSelection={handleToggleDocumentSelection}
              onSelectDocumentRange={handleSelectDocumentRange}
              onSetSelectedDocumentIds={setSelectedDocIds}
              onOpenDocument={handleOpenDocumentTab}
              onImportViaDialog={handleImportViaDialog}
              onImportViaBrowserFiles={handleImportBrowserFiles}
              onClassifyInbox={handleClassifyInbox}
              onClassifySelected={handleClassifySelected}
              onQuickSortSelectedSuggestions={handleQuickSortSelectedSuggestions}
              onEditActiveFolder={(folder) => setFolderModal({ kind: "edit", folder })}
              onRestoreDocument={handleRestoreDocument}
              onRestoreDocumentsBatch={handleRestoreDocumentsBatch}
              onPurgeDocument={handlePurgeDocument}
              onEmptyTrash={handleEmptyTrash}
            />
          )}

          {activeView.kind !== "chat" &&
            (selectedDocuments.length >= 2 ? (
              <BatchInspector
                selectedDocuments={selectedDocuments}
                flatFolders={flatFolders}
                allTags={tags}
                confidenceThreshold={aiStatus?.confidence_threshold ?? 0.65}
                isBusy={isInspectorBusy || isClassifying}
                onClearSelection={() => {
                  setSelectedDocIds([]);
                  setLastClickedDocId(null);
                }}
                onClassifySelected={handleClassifySelected}
                onApplyBatchSuggestions={handleApplyBatchSuggestions}
                onMoveBatchToFolder={handleMoveDocumentsBatch}
                onMergePdfs={handleMergePdfs}
                onAddTagToBatch={handleAddTagToBatch}
                onExportBatchZip={handleExportZip}
                onExportTaxBundle={handleExportTaxBundle}
                onShareDocuments={handleShareDocuments}
                onDeleteBatch={handleDeleteBatch}
              />
            ) : selectedDocDetail !== null ? (
              <DocumentInspector
                document={selectedDocDetail}
                flatFolders={flatFolders}
                allTags={tags}
                confidenceThreshold={aiStatus?.confidence_threshold ?? 0.65}
                isBusy={isInspectorBusy}
                onClose={() => {
                  setSelectedDocIds([]);
                  setLastClickedDocId(null);
                  setSelectedDocDetail(null);
                }}
                onOpenDocument={handleOpenDocumentTab}
                onRenameDocument={handleRenameDocument}
                onPrintDocument={handlePrintDocument}
                onShareDocuments={handleShareDocuments}
                onRevealInFinder={handleRevealInFinder}
                onMarkActionDone={handleMarkActionDone}
                onExportDeadlineIcs={handleExportDeadlineIcs}
                onAssignNextAsn={handleAssignNextAsn}
                onSetDocumentAsn={handleSetDocumentAsn}
                onAddDocumentNote={handleAddDocumentNote}
                onDeleteDocumentNote={handleDeleteDocumentNote}
                onLinkDocuments={handleLinkDocuments}
                onUnlinkDocument={handleUnlinkDocument}
                onRestoreDocument={handleRestoreDocument}
                onPurgeDocument={handlePurgeDocument}
                onVisionAnalyze={handleVisionAnalyze}
                onSaveFinance={handleSaveFinance}
                onSetPaymentStatus={handleSetPaymentStatus}
                onSaveContract={handleSaveContract}
                onCreateRuleFromDoc={handleCreateRuleFromDoc}
                onClassifySingle={handleClassifySingle}
                onAcceptSuggestion={(id, applyRename, customName) =>
                  handleDecideSuggestion(id, "accepted", undefined, applyRename, customName)
                }
                onOverrideSuggestion={(id, fid, applyRename, customName) =>
                  handleDecideSuggestion(id, "overridden", fid, applyRename, customName)
                }
                onIgnoreSuggestion={(id) => handleDecideSuggestion(id, "ignored")}
                onMoveDocument={handleMoveDocument}
                onSaveMetadata={handleSaveMetadata}
                onUpdateDocumentTags={handleUpdateDocumentTags}
                onCreateAndAssignTag={handleCreateAndAssignTag}
                onReextractText={handleReextractText}
                onDeleteDocument={handleDeleteDocument}
              />
            ) : null)}
        </main>
      ) : (
        <main className="viewer-shell">
          <DocumentViewerTab
            documentId={activeTab}
            flatFolders={flatFolders}
            allTags={tags}
            confidenceThreshold={aiStatus?.confidence_threshold ?? 0.65}
            isBusy={isInspectorBusy}
            refreshSignal={viewerRefreshSignal}
            onBackToVault={() => setActiveTab("vault")}
            onCloseTab={handleCloseDocumentTab}
            onRenameDocument={handleRenameDocument}
            onPrintDocument={handlePrintDocument}
            onShareDocuments={handleShareDocuments}
            onRevealInFinder={handleRevealInFinder}
            onRotatePdfPage={handleRotatePdfPage}
            onDeletePdfPage={handleDeletePdfPage}
            onSplitPdfDocument={handleSplitPdfDocument}
            onPdfRedacted={handlePdfRedacted}
            onPdfCompressed={handlePdfCompressed}
            onOpenDocument={handleOpenDocumentTab}
            onMarkActionDone={handleMarkActionDone}
            onExportDeadlineIcs={handleExportDeadlineIcs}
            onAssignNextAsn={handleAssignNextAsn}
            onSetDocumentAsn={handleSetDocumentAsn}
            onAddDocumentNote={handleAddDocumentNote}
            onDeleteDocumentNote={handleDeleteDocumentNote}
            onLinkDocuments={handleLinkDocuments}
            onUnlinkDocument={handleUnlinkDocument}
            onRestoreDocument={handleRestoreDocument}
            onPurgeDocument={handlePurgeDocument}
            onVisionAnalyze={handleVisionAnalyze}
            onSaveFinance={handleSaveFinance}
            onSetPaymentStatus={handleSetPaymentStatus}
            onSaveContract={handleSaveContract}
            onCreateRuleFromDoc={handleCreateRuleFromDoc}
            onClassifySingle={handleClassifySingle}
            onAcceptSuggestion={(id, applyRename, customName) =>
              handleDecideSuggestion(id, "accepted", undefined, applyRename, customName)
            }
            onOverrideSuggestion={(id, fid, applyRename, customName) =>
              handleDecideSuggestion(id, "overridden", fid, applyRename, customName)
            }
            onIgnoreSuggestion={(id) => handleDecideSuggestion(id, "ignored")}
            onMoveDocument={handleMoveDocument}
            onSaveMetadata={handleSaveMetadata}
            onUpdateDocumentTags={handleUpdateDocumentTags}
            onCreateAndAssignTag={handleCreateAndAssignTag}
            onReextractText={handleReextractText}
            onDeleteDocument={handleDeleteDocument}
          />
        </main>
      )}

      {/* Modals */}
      {folderModal && (
        <FolderModal
          mode={folderModal}
          flatFolders={flatFolders}
          onClose={() => setFolderModal(null)}
          onCreate={handleCreateFolder}
          onUpdate={handleUpdateFolder}
          onMove={handleMoveFolder}
        />
      )}

      {showAiModal && (
        <AiSettingsModal
          aiStatus={aiStatus}
          vaultInfo={vaultInfo}
          securityStatus={securityStatus}
          onClose={() => setShowAiModal(false)}
          onRefreshStatus={refreshAiStatus}
          onStartOllama={async () => {
            const status = await api.startLocalOllama();
            setAiStatus(status);
            pushToast(
              status.ollama_reachable ? "success" : "warning",
              status.ollama_reachable
                ? `Lokales Ollama gestartet (${status.configured_model}).`
                : status.message,
            );
          }}
          onStopOllama={async () => {
            const status = await api.stopLocalOllama();
            setAiStatus(status);
            pushToast("info", "Lokales Ollama gestoppt. Regel-Fallback ist aktiv.");
          }}
          onSaveSettings={async (url, model, threshold) => {
            const status = await api.updateAiSettings(url, model, threshold);
            setAiStatus(status);
            pushToast("success", "Lokale KI-Einstellungen aktualisiert.");
          }}
          onChangeVaultLocation={async (newBaseDir, migrateExisting) => {
            const info = await api.changeVaultLocation(newBaseDir, migrateExisting);
            setVaultInfo(info);
            setOpenTabs([]);
            setActiveTab("vault");
            setSelectedDocIds([]);
            setSelectedDocDetail(null);
            await Promise.all([refreshCore(), refreshDocuments()]);
            pushToast("success", `Tresor-Speicherort gewechselt: ${info.base_dir}`);
          }}
          onCreateBackup={async (destDir) => {
            const res = await api.createVaultBackup(destDir);
            pushToast(
              "success",
              `Backup erstellt (${res.files_copied} Dateien): ${res.backup_dir}`,
            );
          }}
          onSyncVault={async () => {
            const report = await api.syncVaultFromDisk();
            await Promise.all([refreshCore(), refreshDocuments()]);
            pushToast(
              "success",
              `Finder-Abgleich: ${report.folders_added} neue Ordner · ${report.documents_imported} neue Dateien${
                report.missing_files.length > 0
                  ? ` · ${report.missing_files.length} fehlend`
                  : ""
              }.`,
            );
          }}
          onSetHotFolder={async (path) => {
            const saved = await api.setHotFolder(path);
            await refreshCore();
            pushToast(
              "info",
              saved
                ? `Überwachter Eingangsordner aktiv: ${saved}`
                : "Überwachter Eingangsordner deaktiviert.",
            );
          }}
          onScanHotFolderNow={async () => {
            const report = await api.scanHotFolderNow();
            summarizeImportReport(report);
            await Promise.all([refreshCore(), refreshDocuments()]);
          }}
          onToggleVaultLock={handleToggleVaultLock}
          onSetSecretPin={handleSetSecretPin}
          onUnlockSecrets={handleUnlockSecrets}
          onLockVault={handleLockVault}
          onToggleSorter={handleToggleSorter}
        />
      )}

      {showSmartRulesModal && (
        <SmartRulesModal
          rules={smartRules}
          flatFolders={flatFolders}
          allTags={tags}
          prefillInput={rulePrefill}
          onClose={() => {
            setShowSmartRulesModal(false);
            setRulePrefill(null);
          }}
          onCreateRule={async (input) => {
            await api.createSmartRule(input);
            await refreshCore();
            pushToast("success", `Smart Rule '${input.name}' gespeichert.`);
          }}
          onUpdateRule={async (id, input) => {
            await api.updateSmartRule(id, input);
            await refreshCore();
            pushToast("success", `Smart Rule '${input.name}' aktualisiert.`);
          }}
          onDeleteRule={async (id) => {
            await api.deleteSmartRule(id);
            await refreshCore();
            pushToast("info", "Smart Rule gelöscht.");
          }}
          onToggleRule={async (id, enabled) => {
            await api.toggleSmartRule(id, enabled);
            await refreshCore();
          }}
          onRunOnInbox={handleRunSmartRulesOnInbox}
        />
      )}

      {/* ⌘K Command Palette */}
      <CommandPalette
        open={showCommandPalette}
        flatFolders={flatFolders}
        smartFolders={smartFolders}
        tags={tags}
        vaultInfo={vaultInfo}
        aiStatus={aiStatus}
        theme={theme}
        onClose={() => setShowCommandPalette(false)}
        onSelectView={(v) => {
          setActiveTab("vault");
          setActiveView(v);
          setStatusFilter("all");
          setSelectedDocIds([]);
          setLastClickedDocId(null);
        }}
        onOpenDocument={handleOpenDocumentTab}
        onImportViaDialog={handleImportViaDialog}
        onImportPhotosAsPdf={handleImportPhotosAsPdf}
        onImportFromClipboard={handleImportFromClipboard}
        onImportFromAppleMail={handleImportFromAppleMail}
        onToggleSorter={handleToggleSorter}
        onLockVault={handleLockVault}
        onUnlockSecrets={handleUnlockSecrets}
        onCreateFolder={() => setFolderModal({ kind: "create", parentId: null })}
        onClassifyInbox={handleClassifyInbox}
        onOpenSmartRules={() => {
          setRulePrefill(null);
          setShowSmartRulesModal(true);
        }}
        onRunSmartRules={handleRunSmartRulesOnInbox}
        onRebuildSemanticIndex={handleRebuildSemanticIndex}
        onCheckDeadlines={handleCheckDeadlines}
        onToggleOllama={async () => {
          try {
            if (aiStatus?.active_mode === "ollama") {
              const status = await api.stopLocalOllama();
              setAiStatus(status);
              pushToast("info", "Lokales Ollama gestoppt.");
            } else {
              const status = await api.startLocalOllama();
              setAiStatus(status);
              pushToast(
                status.ollama_reachable ? "success" : "warning",
                status.ollama_reachable
                  ? `Lokales Ollama gestartet (${status.configured_model}).`
                  : status.message,
              );
            }
          } catch (err) {
            pushToast("error", String(err));
          }
        }}
        onSyncVault={async () => {
          try {
            const report = await api.syncVaultFromDisk();
            await Promise.all([refreshCore(), refreshDocuments()]);
            pushToast(
              "success",
              `Finder-Abgleich: ${report.folders_added} neue Ordner · ${report.documents_imported} neue Dateien.`,
            );
          } catch (err) {
            pushToast("error", String(err));
          }
        }}
        onOpenSettings={() => setShowAiModal(true)}
        onToggleTheme={toggleLightDarkMode}
      />

      {/* Live Design & Styling Studio Slide-Over Drawer */}
      {showDesignStudio && (
        <DesignStudioModal
          design={design}
          onChange={setDesign}
          onClose={() => setShowDesignStudio(false)}
        />
      )}

      {/* Touch ID / PIN Full-Screen Vault Lock Overlay */}
      {securityStatus?.app_locked && (
        <VaultLockOverlay
          security={securityStatus}
          onUnlockTouchId={handleUnlockTouchId}
          onUnlockPin={handleUnlockPin}
        />
      )}

      {/* Toasts */}
      {toasts.length > 0 && (
        <div className="toast-stack" role="status" aria-live="polite">
          {toasts.map((toast) => (
            <div key={toast.id} className={`toast toast-${toast.kind}`}>
              <span>{toast.text}</span>
              {toast.action && (
                <button
                  type="button"
                  className="toast-action-btn"
                  onClick={() => {
                    toast.action?.onClick();
                    setToasts((prev) => prev.filter((t) => t.id !== toast.id));
                  }}
                >
                  {toast.action.label}
                </button>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export default App;
