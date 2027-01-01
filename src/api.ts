import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AiStatus,
  AiSuggestion,
  ArchiveChatResponse,
  ArchiveChatTurn,
  BackupResult,
  BatchApplyResult,
  BatchClassifyResult,
  BatchSuggestionDecision,
  CompressPdfResult,
  ContractOverview,
  DeadlineCheckReport,
  DocumentDetail,
  DocumentDiffResult,
  DocumentNote,
  DocumentQaResponse,
  DocumentSummary,
  DocumentViewerData,
  Folder,
  FolderTreeNode,
  GiroCodePayload,
  HybridSearchResultItem,
  ImportReport,
  LinkedDocument,
  RedactPdfResult,
  RedactionBoxInput,
  RuleRunReport,
  SearchResultItem,
  SecurityStatus,
  SemanticIndexReport,
  SensitiveTermHit,
  SimilarDocumentHit,
  SmartFolder,
  SmartFolderFilter,
  SmartRule,
  SmartRuleInput,
  SyncVaultReport,
  Tag,
  TaxExportReport,
  VaultInfo,
} from "./types";

export const IS_MAC =
  typeof navigator !== "undefined" &&
  /mac|iphone|ipad/i.test(navigator.platform || navigator.userAgent);

export const MOD_KEY = IS_MAC ? "⌘" : "Strg+";
export const SORTER_SHORTCUT = IS_MAC ? "⌥⇧D" : "Alt+Shift+D";
export const LOCK_SHORTCUT = IS_MAC ? "⌘⇧L" : "Strg+Shift+L";
export const FILE_MANAGER_LABEL = IS_MAC ? "Finder" : "Explorer / Dateimanager";

export const ALLOWED_EXTENSIONS = [
  "pdf",
  "docx",
  "odt",
  "txt",
  "md",
  "csv",
  "xlsx",
  "eml",
];

export const api = {
  // System, Vault Relocation, Backup, Finder-Sync & Hot-Folder
  getVaultInfo: () => invoke<VaultInfo>("get_vault_info"),
  seedDemoData: () => invoke<ImportReport>("seed_demo_data"),
  changeVaultLocation: (newBaseDir: string, migrateExisting: boolean) =>
    invoke<VaultInfo>("change_vault_location", { newBaseDir, migrateExisting }),
  createVaultBackup: (destinationDir: string) =>
    invoke<BackupResult>("create_vault_backup", { destinationDir }),
  syncVaultFromDisk: () => invoke<SyncVaultReport>("sync_vault_from_disk"),
  setHotFolder: (path: string | null) =>
    invoke<string | null>("set_hot_folder", { path }),
  scanHotFolderNow: () => invoke<ImportReport>("scan_hot_folder_now"),

  // Tags & ZIP Export
  listTags: () => invoke<Tag[]>("list_tags"),
  createTag: (name: string, color?: string | null) =>
    invoke<Tag>("create_tag", { name, color: color ?? null }),
  deleteTag: (id: number) => invoke<void>("delete_tag", { id }),
  setDocumentTags: (documentId: number, tagIds: number[]) =>
    invoke<DocumentDetail>("set_document_tags", { documentId, tagIds }),
  addTagToDocuments: (documentIds: number[], tagId: number) =>
    invoke<number>("add_tag_to_documents", { documentIds, tagId }),
  exportDocumentsZip: (documentIds: number[], destinationZipPath: string) =>
    invoke<number>("export_documents_zip", { documentIds, destinationZipPath }),

  // Folders
  listFolders: () => invoke<Folder[]>("list_folders"),
  createFolder: (parentId: number | null, name: string, description: string) =>
    invoke<Folder>("create_folder", {
      parentId,
      name,
      description,
    }),
  updateFolder: (id: number, name: string, description: string) =>
    invoke<Folder>("update_folder", {
      id,
      name,
      description,
    }),
  moveFolder: (id: number, newParentId: number | null) =>
    invoke<Folder>("move_folder", {
      id,
      newParentId,
    }),
  deleteFolder: (id: number, moveDocsToInbox: boolean) =>
    invoke<number>("delete_folder", {
      id,
      moveDocsToInbox,
    }),

  // Documents
  listDocuments: (params: {
    folderId?: number | null;
    inboxOnly?: boolean;
    dueOnly?: boolean;
    tagId?: number | null;
    statusFilter?: string | null;
    dateFrom?: string | null;
    dateTo?: string | null;
    senderFilter?: string | null;
  }) =>
    invoke<DocumentSummary[]>("list_documents", {
      folderId: params.folderId ?? null,
      inboxOnly: params.inboxOnly ?? false,
      dueOnly: params.dueOnly ?? false,
      tagId: params.tagId ?? null,
      statusFilter: params.statusFilter ?? null,
      dateFrom: params.dateFrom ?? null,
      dateTo: params.dateTo ?? null,
      senderFilter: params.senderFilter ?? null,
    }),

  getDocumentDetail: (id: number) => invoke<DocumentDetail>("get_document_detail", { id }),

  importFiles: (paths: string[], targetFolderId: number | null) =>
    invoke<ImportReport>("import_files", {
      paths,
      targetFolderId,
    }),

  importFileBytes: (fileName: string, bytes: number[], targetFolderId: number | null) =>
    invoke<ImportReport>("import_file_bytes", {
      fileName,
      bytes,
      targetFolderId,
    }),

  moveDocument: (documentId: number, targetFolderId: number | null) =>
    invoke<DocumentSummary>("move_document", {
      documentId,
      targetFolderId,
    }),

  updateDocumentMetadata: (
    documentId: number,
    docDate: string | null,
    dueDate: string | null,
    dueLabel: string | null,
    sender: string | null,
  ) =>
    invoke<DocumentDetail>("update_document_metadata", {
      documentId,
      docDate,
      dueDate,
      dueLabel,
      sender,
    }),

  renameDocument: (documentId: number, newName: string) =>
    invoke<DocumentDetail>("rename_document", {
      documentId,
      newName,
    }),

  suggestDocumentFileName: (documentId: number) =>
    invoke<string | null>("suggest_document_file_name", { documentId }),

  shareDocuments: (documentIds: number[], anchorX: number, anchorY: number) =>
    invoke<void>("share_documents", {
      documentIds,
      anchorX,
      anchorY,
    }),

  printDocument: (documentId: number) =>
    invoke<"native_pdf" | "webview_print">("print_document", { documentId }),

  revealDocumentInFinder: (documentId: number) =>
    invoke<void>("reveal_document_in_finder", { documentId }),

  exportDeadlineIcs: (
    documentId: number,
    openInCalendar = true,
    savePath?: string | null,
  ) =>
    invoke<string>("export_deadline_ics", {
      documentId,
      openInCalendar,
      savePath: savePath ?? null,
    }),

  deleteDocument: (documentId: number) =>
    invoke<void>("delete_document", { documentId }),

  moveDocumentsBatch: (documentIds: number[], targetFolderId: number | null) =>
    invoke<BatchApplyResult>("move_documents_batch", {
      documentIds,
      targetFolderId,
    }),

  deleteDocumentsBatch: (documentIds: number[]) =>
    invoke<number>("delete_documents_batch", { documentIds }),

  // Trash / Soft-Delete & Undo
  listTrashDocuments: () => invoke<DocumentSummary[]>("list_trash_documents"),
  restoreDocument: (documentId: number) =>
    invoke<DocumentSummary>("restore_document", { documentId }),
  restoreDocumentsBatch: (documentIds: number[]) =>
    invoke<BatchApplyResult>("restore_documents_batch", { documentIds }),
  purgeDocument: (documentId: number) =>
    invoke<void>("purge_document", { documentId }),
  emptyTrash: () => invoke<number>("empty_trash"),
  markDocumentActionDone: (documentId: number) =>
    invoke<DocumentDetail>("mark_document_action_done", { documentId }),

  // Notes, Links, ASN & Smart Folders
  addDocumentNote: (documentId: number, content: string) =>
    invoke<DocumentNote>("add_document_note", { documentId, content }),
  deleteDocumentNote: (noteId: number) =>
    invoke<void>("delete_document_note", { noteId }),
  linkDocuments: (
    sourceDocumentId: number,
    targetDocumentId: number,
    relationLabel?: string | null,
  ) =>
    invoke<LinkedDocument[]>("link_documents", {
      sourceDocumentId,
      targetDocumentId,
      relationLabel: relationLabel ?? "Verknüpft",
    }),
  unlinkDocuments: (linkId: number) =>
    invoke<void>("unlink_documents", { linkId }),
  assignNextAsn: (documentId: number) =>
    invoke<DocumentDetail>("assign_next_asn", { documentId }),
  setDocumentAsn: (documentId: number, asn: number | null) =>
    invoke<DocumentDetail>("set_document_asn", { documentId, asn }),
  listSmartFolders: () => invoke<SmartFolder[]>("list_smart_folders"),
  createSmartFolder: (
    name: string,
    filter: SmartFolderFilter,
    icon?: string | null,
    color?: string | null,
  ) =>
    invoke<SmartFolder>("create_smart_folder", {
      name,
      icon: icon ?? "filter",
      color: color ?? "#3b5bdb",
      filter,
    }),
  deleteSmartFolder: (id: number) => invoke<void>("delete_smart_folder", { id }),
  listSmartFolderDocuments: (smartFolderId: number) =>
    invoke<DocumentSummary[]>("list_smart_folder_documents", { smartFolderId }),

  reextractDocumentText: (documentId: number) =>
    invoke<DocumentDetail>("reextract_document_text", { documentId }),

  getDocumentViewerData: (documentId: number) =>
    invoke<DocumentViewerData>("get_document_viewer_data", { documentId }),

  // Native PDF Tools (Apple PDFKit)
  rotatePdfPage: (documentId: number, pageNumber: number, degrees: number) =>
    invoke<DocumentDetail>("rotate_pdf_page", { documentId, pageNumber, degrees }),
  deletePdfPage: (documentId: number, pageNumber: number) =>
    invoke<DocumentDetail>("delete_pdf_page", { documentId, pageNumber }),
  mergePdfDocuments: (
    documentIds: number[],
    mergedFileName: string,
    targetFolderId: number | null,
  ) =>
    invoke<DocumentSummary>("merge_pdf_documents", {
      documentIds,
      mergedFileName,
      targetFolderId,
    }),
  splitPdfDocument: (documentId: number, splitAfterPage: number) =>
    invoke<DocumentSummary[]>("split_pdf_document", {
      documentId,
      splitAfterPage,
    }),

  // Full-text search (FTS5)
  searchDocuments: (params: {
    query: string;
    folderId?: number | null;
    inboxOnly?: boolean;
    dueOnly?: boolean;
    tagId?: number | null;
    statusFilter?: string | null;
    dateFrom?: string | null;
    dateTo?: string | null;
    senderFilter?: string | null;
  }) =>
    invoke<SearchResultItem[]>("search_documents", {
      query: params.query,
      folderId: params.folderId ?? null,
      inboxOnly: params.inboxOnly ?? false,
      dueOnly: params.dueOnly ?? false,
      tagId: params.tagId ?? null,
      statusFilter: params.statusFilter ?? null,
      dateFrom: params.dateFrom ?? null,
      dateTo: params.dateTo ?? null,
      senderFilter: params.senderFilter ?? null,
    }),

  // Local AI Classification & Ollama Control
  checkAiStatus: () => invoke<AiStatus>("check_ai_status"),
  startLocalOllama: () => invoke<AiStatus>("start_local_ollama"),
  stopLocalOllama: () => invoke<AiStatus>("stop_local_ollama"),
  updateAiSettings: (
    ollamaUrl: string,
    ollamaModel: string,
    confidenceThreshold: number,
  ) =>
    invoke<AiStatus>("update_ai_settings", {
      ollamaUrl,
      ollamaModel,
      confidenceThreshold,
    }),
  classifyDocument: (documentId: number) =>
    invoke<AiSuggestion>("classify_document", { documentId }),
  classifyDocuments: (documentIds: number[]) =>
    invoke<BatchClassifyResult>("classify_documents", { documentIds }),
  classifyInbox: () => invoke<BatchClassifyResult>("classify_inbox"),
  decideSuggestion: (
    suggestionId: number,
    decision: "accepted" | "overridden" | "ignored",
    overrideFolderId?: number | null,
    applyRename?: boolean,
    customFileName?: string | null,
  ) =>
    invoke<DocumentSummary>("decide_suggestion", {
      suggestionId,
      decision,
      overrideFolderId: overrideFolderId ?? null,
      applyRename: applyRename ?? false,
      customFileName: customFileName ?? null,
    }),
  applyBatchSuggestions: (decisions: BatchSuggestionDecision[]) =>
    invoke<BatchApplyResult>("apply_batch_suggestions", { decisions }),
  askDocumentAi: (documentId: number, question: string) =>
    invoke<DocumentQaResponse>("ask_document_ai", { documentId, question }),

  // Paket 2: Finance, GiroCode (EPC-QR), Tax CSV Export & Contracts
  generateGiroCode: (documentId: number) =>
    invoke<GiroCodePayload>("generate_girocode", { documentId }),
  updateDocumentFinance: (params: {
    documentId: number;
    invoiceAmount: number | null;
    invoiceCurrency?: string | null;
    invoiceVatAmount: number | null;
    invoiceIban: string | null;
    invoiceBic: string | null;
    invoiceRecipient: string | null;
    invoiceReference: string | null;
    invoiceNumber: string | null;
    paymentStatus: "none" | "unpaid" | "paid";
  }) =>
    invoke<DocumentDetail>("update_document_finance", {
      documentId: params.documentId,
      invoiceAmount: params.invoiceAmount,
      invoiceCurrency: params.invoiceCurrency ?? "EUR",
      invoiceVatAmount: params.invoiceVatAmount,
      invoiceIban: params.invoiceIban,
      invoiceBic: params.invoiceBic,
      invoiceRecipient: params.invoiceRecipient,
      invoiceReference: params.invoiceReference,
      invoiceNumber: params.invoiceNumber,
      paymentStatus: params.paymentStatus,
    }),
  setPaymentStatus: (documentId: number, paymentStatus: "none" | "unpaid" | "paid") =>
    invoke<DocumentDetail>("set_payment_status", { documentId, paymentStatus }),
  updateDocumentContract: (params: {
    documentId: number;
    isContract: boolean;
    contractStart: string | null;
    contractEnd: string | null;
    noticePeriodDays: number | null;
    autoRenewalMonths: number | null;
    cancelByDate?: string | null;
    contractMonthlyCost: number | null;
  }) =>
    invoke<DocumentDetail>("update_document_contract", {
      documentId: params.documentId,
      isContract: params.isContract,
      contractStart: params.contractStart,
      contractEnd: params.contractEnd,
      noticePeriodDays: params.noticePeriodDays,
      autoRenewalMonths: params.autoRenewalMonths,
      cancelByDate: params.cancelByDate ?? null,
      contractMonthlyCost: params.contractMonthlyCost,
    }),
  listContracts: () => invoke<ContractOverview>("list_contracts"),
  checkAndNotifyDeadlines: (sendNotification = false) =>
    invoke<DeadlineCheckReport>("check_and_notify_deadlines", { sendNotification }),
  exportTaxBundleZip: (documentIds: number[], destinationZipPath: string) =>
    invoke<TaxExportReport>("export_tax_bundle_zip", {
      documentIds,
      destinationZipPath,
    }),

  // Paket 2: Deterministic Smart Rules Engine (Hazel-style)
  listSmartRules: () => invoke<SmartRule[]>("list_smart_rules"),
  createSmartRule: (input: SmartRuleInput) =>
    invoke<SmartRule>("create_smart_rule", { input }),
  updateSmartRule: (id: number, input: SmartRuleInput) =>
    invoke<SmartRule>("update_smart_rule", { id, input }),
  deleteSmartRule: (id: number) => invoke<void>("delete_smart_rule", { id }),
  toggleSmartRule: (id: number, enabled: boolean) =>
    invoke<SmartRule>("toggle_smart_rule", { id, enabled }),
  previewSmartRule: (input: SmartRuleInput) =>
    invoke<DocumentSummary[]>("preview_smart_rule", { input }),
  runSmartRulesOnInbox: () => invoke<RuleRunReport>("run_smart_rules_on_inbox"),

  // Paket 2: Semantic Embeddings, Hybrid Search, Similar Docs & Archive RAG Chat
  rebuildSemanticIndex: (force = false) =>
    invoke<SemanticIndexReport>("rebuild_semantic_index", { force }),
  hybridSearchDocuments: (params: {
    query: string;
    folderId?: number | null;
    inboxOnly?: boolean;
    dueOnly?: boolean;
    tagId?: number | null;
    statusFilter?: string | null;
    dateFrom?: string | null;
    dateTo?: string | null;
    senderFilter?: string | null;
  }) =>
    invoke<HybridSearchResultItem[]>("hybrid_search_documents", {
      query: params.query,
      folderId: params.folderId ?? null,
      inboxOnly: params.inboxOnly ?? false,
      dueOnly: params.dueOnly ?? false,
      tagId: params.tagId ?? null,
      statusFilter: params.statusFilter ?? null,
      dateFrom: params.dateFrom ?? null,
      dateTo: params.dateTo ?? null,
      senderFilter: params.senderFilter ?? null,
    }),
  findSimilarDocuments: (documentId: number, limit = 5) =>
    invoke<SimilarDocumentHit[]>("find_similar_documents", { documentId, limit }),
  chatWithArchive: (params: {
    question: string;
    history: ArchiveChatTurn[];
    folderId?: number | null;
    tagId?: number | null;
    year?: string | null;
  }) =>
    invoke<ArchiveChatResponse>("chat_with_archive", {
      question: params.question,
      history: params.history,
      folderId: params.folderId ?? null,
      tagId: params.tagId ?? null,
      year: params.year ?? null,
    }),

  // Paket 2: Multimodal Vision Scan (gemma3:4b) & Receipt Photo -> PDF Import
  visionAnalyzeDocument: (documentId: number) =>
    invoke<DocumentDetail>("vision_analyze_document", { documentId }),
  importPhotoAsPdf: (paths: string[], targetFolderId: number | null) =>
    invoke<ImportReport>("import_photo_as_pdf", { paths, targetFolderId }),

  // Paket 3: Touch ID Lock & AES-256-GCM Secret Folders
  getSecurityStatus: () => invoke<SecurityStatus>("get_security_status"),
  lockVault: () => invoke<SecurityStatus>("lock_vault"),
  setVaultLockEnabled: (enabled: boolean) =>
    invoke<SecurityStatus>("set_vault_lock_enabled", { enabled }),
  unlockWithTouchId: (
    reason?: string | null,
    unlockApp = true,
    unlockSecrets = true,
  ) =>
    invoke<SecurityStatus>("unlock_with_touch_id", {
      reason: reason ?? null,
      unlockApp,
      unlockSecrets,
    }),
  setSecretPin: (pin: string | null) =>
    invoke<SecurityStatus>("set_secret_pin", { pin }),
  unlockWithPin: (pin: string) =>
    invoke<SecurityStatus>("unlock_with_pin", { pin }),
  setFolderSecret: (folderId: number, isSecret: boolean) =>
    invoke<Folder>("set_folder_secret", { folderId, isSecret }),

  // Paket 3: True PDF Redaction & Compression
  detectSensitiveTerms: (documentId: number) =>
    invoke<SensitiveTermHit[]>("detect_sensitive_terms", { documentId }),
  redactPdfDocument: (
    documentId: number,
    terms: string[],
    boxes?: RedactionBoxInput[],
    saveAsCopy = true,
  ) =>
    invoke<RedactPdfResult>("redact_pdf_document", {
      documentId,
      terms,
      boxes: boxes ?? [],
      saveAsCopy,
    }),
  compressPdfDocument: (
    documentId: number,
    level: "balanced" | "strong" | "high" = "balanced",
    saveAsCopy = false,
  ) =>
    invoke<CompressPdfResult>("compress_pdf_document", {
      documentId,
      level,
      saveAsCopy,
    }),

  // Paket 3: Clipboard Capture, Apple Mail Import, Split-View Diff & Sorter Window
  importFromClipboard: (targetFolderId: number | null) =>
    invoke<ImportReport>("import_from_clipboard", { targetFolderId }),
  importFromAppleMail: (
    mailboxName: string | null,
    targetFolderId: number | null,
  ) =>
    invoke<ImportReport>("import_from_apple_mail", {
      mailboxName,
      targetFolderId,
    }),
  compareDocumentsDiff: (leftDocumentId: number, rightDocumentId: number) =>
    invoke<DocumentDiffResult>("compare_documents_diff", {
      leftDocumentId,
      rightDocumentId,
    }),
  toggleSorterWindow: () => invoke<boolean>("toggle_sorter_window"),
  showMainWindow: () => invoke<void>("show_main_window"),
  notifyVaultChanged: (importedCount: number) =>
    invoke<void>("notify_vault_changed", { importedCount }),

  pickPhotosToScan: async (): Promise<string[]> => {
    const selected = await open({
      multiple: true,
      directory: false,
      title: "Kassenbon / Beleg-Foto als PDF importieren",
      filters: [
        {
          name: "Fotos & Belege",
          extensions: ["jpg", "jpeg", "png", "heic", "webp", "tiff", "tif"],
        },
      ],
    });
    if (!selected) return [];
    return Array.isArray(selected) ? selected : [selected];
  },

  // Native File Picker via Tauri Dialog Plugin
  pickFilesToImport: async (): Promise<string[]> => {
    const selected = await open({
      multiple: true,
      directory: false,
      title: "Dokumente importieren",
      filters: [
        {
          name: "Unterstützte Dokumente",
          extensions: ALLOWED_EXTENSIONS,
        },
        {
          name: "Alle Dateien (Filter prüft beim Import)",
          extensions: ["*"],
        },
      ],
    });
    if (!selected) return [];
    return Array.isArray(selected) ? selected : [selected];
  },

  pickDirectory: async (title: string): Promise<string | null> => {
    const selected = await open({
      multiple: false,
      directory: true,
      title,
    });
    if (!selected) return null;
    return Array.isArray(selected) ? selected[0] ?? null : selected;
  },

  pickZipSavePath: async (defaultFileName: string): Promise<string | null> => {
    const chosen = await save({
      title: "Dokumente als ZIP exportieren",
      defaultPath: defaultFileName,
      filters: [{ name: "ZIP-Archiv", extensions: ["zip"] }],
    });
    return chosen ?? null;
  },
};

export function formatEuro(amount: number | null | undefined, currency = "EUR"): string | null {
  if (amount === null || amount === undefined || Number.isNaN(amount)) return null;
  try {
    return new Intl.NumberFormat("de-DE", {
      style: "currency",
      currency: currency || "EUR",
    }).format(amount);
  } catch {
    return `${amount.toFixed(2).replace(".", ",")} €`;
  }
}

export function formatAsn(asn: number | null | undefined): string | null {
  if (asn === null || asn === undefined) return null;
  return `ASN-${String(asn).padStart(4, "0")}`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function buildFolderTree(folders: Folder[]): FolderTreeNode[] {
  const byId = new Map<number, FolderTreeNode>();
  for (const f of folders) {
    byId.set(f.id, { ...f, children: [], relativePath: f.name, depth: 0 });
  }

  const roots: FolderTreeNode[] = [];
  for (const node of byId.values()) {
    if (node.parent_id !== null && byId.has(node.parent_id)) {
      byId.get(node.parent_id)!.children.push(node);
    } else {
      roots.push(node);
    }
  }

  const sortAndAnnotate = (nodes: FolderTreeNode[], prefix: string, depth: number) => {
    nodes.sort((a, b) => a.name.localeCompare(b.name, "de", { sensitivity: "base" }));
    for (const node of nodes) {
      node.depth = depth;
      node.relativePath = prefix ? `${prefix}/${node.name}` : node.name;
      sortAndAnnotate(node.children, node.relativePath, depth + 1);
    }
  };

  sortAndAnnotate(roots, "", 0);
  return roots;
}

export function flattenFolderTree(nodes: FolderTreeNode[]): FolderTreeNode[] {
  const out: FolderTreeNode[] = [];
  const visit = (list: FolderTreeNode[]) => {
    for (const n of list) {
      out.push(n);
      visit(n.children);
    }
  };
  visit(nodes);
  return out;
}
