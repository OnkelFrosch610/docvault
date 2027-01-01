export interface Folder {
  id: number;
  parent_id: number | null;
  name: string;
  disk_path: string;
  description: string;
  is_secret: boolean;
  document_count: number;
  created_at: string;
  updated_at: string;
}

export interface FolderTreeNode extends Folder {
  children: FolderTreeNode[];
  relativePath: string;
  depth: number;
}

export interface Tag {
  id: number;
  name: string;
  color: string;
  document_count: number;
}

export interface DocumentNote {
  id: number;
  document_id: number;
  content: string;
  created_at: string;
  updated_at: string;
}

export interface LinkedDocument {
  link_id: number;
  document_id: number;
  file_name: string;
  folder_path: string | null;
  doc_date: string | null;
  sender: string | null;
  asn: number | null;
  relation_label: string;
  created_at: string;
}

export interface SmartFolderFilter {
  query?: string | null;
  status?: string | null;
  tag_id?: number | null;
  without_tags?: boolean;
  has_due_date?: boolean;
  due_within_days?: number | null;
  action_required_only?: boolean;
  date_from?: string | null;
  date_to?: string | null;
  sender?: string | null;
  has_asn?: boolean;
  unpaid_only?: boolean;
  contracts_only?: boolean;
}

export interface SmartFolder {
  id: number;
  name: string;
  icon: string;
  color: string;
  filter: SmartFolderFilter;
  document_count: number;
  created_at: string;
}

export type DocumentStatus = "inbox" | "suggested" | "filed";
export type ActionType = "pay" | "sign" | "reply" | "review" | "archive";

export interface AiSuggestion {
  id: number;
  document_id: number;
  suggested_folder_id: number | null;
  suggested_folder_path: string | null;
  suggested_file_name: string | null;
  suggested_due_date: string | null;
  suggested_due_label: string | null;
  suggested_tags: string[];
  suggested_summary: string | null;
  suggested_action_item: string | null;
  suggested_action_type: ActionType | string | null;
  confidence: number;
  doc_date: string | null;
  sender: string | null;
  reasoning: string;
  source: "ollama" | "fallback";
  decision: "pending" | "accepted" | "overridden" | "ignored";
  created_at: string;
  decided_at: string | null;
}

export interface DocumentSummary {
  id: number;
  folder_id: number | null;
  folder_path: string | null;
  file_name: string;
  disk_path: string;
  mime_type: string;
  file_size: number;
  sha256: string;
  doc_date: string | null;
  due_date: string | null;
  due_label: string | null;
  sender: string | null;
  summary: string | null;
  action_item: string | null;
  action_type: ActionType | string | null;
  asn: number | null;
  deleted_at: string | null;
  invoice_amount: number | null;
  invoice_currency: string | null;
  invoice_vat_amount: number | null;
  invoice_iban: string | null;
  invoice_bic: string | null;
  invoice_recipient: string | null;
  invoice_reference: string | null;
  invoice_number: string | null;
  payment_status: "none" | "unpaid" | "paid";
  is_contract: boolean;
  contract_start: string | null;
  contract_end: string | null;
  notice_period_days: number | null;
  auto_renewal_months: number | null;
  cancel_by_date: string | null;
  contract_monthly_cost: number | null;
  is_encrypted: boolean;
  status: DocumentStatus;
  needs_ocr: boolean;
  tags: Tag[];
  created_at: string;
  updated_at: string;
  pending_suggestion: AiSuggestion | null;
}

export interface DocumentDetail extends Omit<DocumentSummary, "pending_suggestion"> {
  extracted_text: string;
  notes: DocumentNote[];
  linked_documents: LinkedDocument[];
  latest_suggestion: AiSuggestion | null;
}

export interface SearchResultItem {
  document: DocumentSummary;
  snippet: string;
  rank: number;
}

export interface ImportSkippedItem {
  file_name: string;
  reason: string;
  existing_document_id: number | null;
}

export interface ImportReport {
  imported: DocumentSummary[];
  duplicates: ImportSkippedItem[];
  ignored_images: ImportSkippedItem[];
  unsupported: ImportSkippedItem[];
  errors: ImportSkippedItem[];
}

export interface AiStatus {
  ollama_reachable: boolean;
  active_mode: "ollama" | "fallback";
  ollama_url: string;
  configured_model: string;
  available_models: string[];
  confidence_threshold: number;
  message: string;
}

export interface VaultInfo {
  base_dir: string;
  vault_root: string;
  db_path: string;
  hot_folder_path: string | null;
  inbox_count: number;
  suggested_count: number;
  filed_count: number;
  due_count: number;
  trash_count: number;
  action_required_count: number;
  unpaid_count: number;
  contracts_count: number;
  contracts_urgent_count: number;
  active_rules_count: number;
  embedded_documents_count: number;
  total_documents: number;
  total_folders: number;
  journal_mode: string;
  ocr_provider: string;
  learned_examples_count: number;
}

export interface SyncVaultReport {
  folders_added: number;
  documents_imported: number;
  duplicates_skipped: number;
  missing_files: string[];
}

export interface BackupResult {
  backup_dir: string;
  files_copied: number;
}

export interface BatchClassifyResult {
  processed: number;
  suggestions_created: number;
  used_source: string;
  suggestions: AiSuggestion[];
}

export interface BatchSuggestionDecision {
  suggestion_id: number;
  decision: "accepted" | "overridden" | "ignored";
  override_folder_id?: number | null;
  apply_rename?: boolean;
  custom_file_name?: string | null;
}

export interface BatchOperationFailure {
  id: number;
  reason: string;
}

export interface BatchApplyResult {
  succeeded: DocumentSummary[];
  failed: BatchOperationFailure[];
}

export type ActiveView =
  | { kind: "inbox" }
  | { kind: "due" }
  | { kind: "all" }
  | { kind: "chat" }
  | { kind: "contracts" }
  | { kind: "tag"; tagId: number }
  | { kind: "smart"; smartFolderId: number }
  | { kind: "trash" }
  | { kind: "folder"; folderId: number };

export interface TextRun {
  text: string;
  bold: boolean;
  italic: boolean;
  underline: boolean;
}

export type RichBlock =
  | { type: "heading"; level: number; runs: TextRun[] }
  | { type: "paragraph"; runs: TextRun[] }
  | { type: "list_item"; level: number; runs: TextRun[] }
  | { type: "table"; rows: string[][] };

export interface SheetData {
  name: string;
  headers: string[];
  rows: string[][];
  total_rows: number;
  truncated: boolean;
}

export type DocumentViewerData =
  | { kind: "pdf"; base64_data: string; file_size: number }
  | { kind: "rich_doc"; blocks: RichBlock[] }
  | { kind: "spreadsheet"; sheets: SheetData[] }
  | { kind: "markdown"; content: string }
  | {
      kind: "email";
      from: string;
      to: string;
      subject: string;
      date: string;
      body: string;
      attachments: string[];
    }
  | { kind: "plain_text"; content: string };

export interface OpenDocumentTab {
  documentId: number;
  fileName: string;
}

export interface DocumentQaResponse {
  answer: string;
  source: string;
  model: string;
}

// Paket 2 Types
export interface GiroCodePayload {
  svg: string;
  payload: string;
  iban: string;
  iban_formatted: string;
  iban_valid: boolean;
  bic: string | null;
  recipient: string;
  amount: number | null;
  currency: string;
  reference: string;
}

export interface TaxExportReport {
  files_exported: number;
  total_amount: number;
  total_vat: number;
  unpaid_count: number;
  csv_included: boolean;
  zip_path: string;
}

export interface ContractOverview {
  contracts: DocumentSummary[];
  total_monthly_cost: number;
  total_yearly_cost: number;
  urgent_count: number;
}

export interface DeadlineAlertItem {
  document_id: number;
  file_name: string;
  kind: "contract" | "invoice" | string;
  date: string;
  days_remaining: number;
  label: string;
}

export interface DeadlineCheckReport {
  alerts: DeadlineAlertItem[];
  notification_sent: boolean;
}

export interface SmartRule {
  id: number;
  name: string;
  enabled: boolean;
  priority: number;
  match_mode: "all" | "any";
  match_filename: string;
  match_text: string;
  match_sender: string;
  match_extension: string;
  target_folder_id: number | null;
  target_folder_path: string | null;
  set_sender: string | null;
  add_tag_ids: number[];
  rename_pattern: string | null;
  set_action_type: string | null;
  set_action_item: string | null;
  assign_asn: boolean;
  times_applied: number;
  created_at: string;
}

export interface SmartRuleInput {
  name: string;
  enabled: boolean;
  priority?: number;
  match_mode?: "all" | "any";
  match_filename?: string;
  match_text?: string;
  match_sender?: string;
  match_extension?: string;
  target_folder_id?: number | null;
  set_sender?: string | null;
  add_tag_ids?: number[];
  rename_pattern?: string | null;
  set_action_type?: string | null;
  set_action_item?: string | null;
  assign_asn?: boolean;
}

export interface RuleAppliedHit {
  document_id: number;
  file_name: string;
  rule_id: number;
  rule_name: string;
  target_folder_path: string | null;
}

export interface RuleRunReport {
  evaluated: number;
  matched: number;
  hits: RuleAppliedHit[];
}

export interface SemanticIndexReport {
  indexed: number;
  skipped: number;
  total_documents: number;
  model: string;
  used_ollama: boolean;
}

export interface HybridSearchResultItem {
  document: DocumentSummary;
  snippet: string;
  score: number;
  similarity: number;
  match_mode: "hybrid" | "fts5" | "semantic" | string;
}

export interface SimilarDocumentHit {
  document: DocumentSummary;
  similarity: number;
  relation_hint: string;
}

export interface ArchiveChatTurn {
  role: "user" | "assistant";
  content: string;
}

export interface ChatSourceDoc {
  document_id: number;
  file_name: string;
  folder_path: string | null;
  doc_date: string | null;
  sender: string | null;
  invoice_amount: number | null;
  asn: number | null;
  similarity: number;
  excerpt: string;
}

export interface ArchiveChatResponse {
  answer: string;
  sources: ChatSourceDoc[];
  source_mode: "ollama" | "fallback" | string;
  model: string;
  total_scanned: number;
  computed_sum: number | null;
}

// Paket 3 Types
export interface SecurityStatus {
  biometric_available: boolean;
  biometric_label: string;
  vault_lock_enabled: boolean;
  app_locked: boolean;
  secret_unlocked: boolean;
  secret_folders_count: number;
  encrypted_docs_count: number;
  has_pin: boolean;
  global_shortcut: string;
}

export interface RedactionBoxInput {
  page_number: number;
  x_pct: number;
  y_pct: number;
  w_pct: number;
  h_pct: number;
}

export interface SensitiveTermHit {
  category: string;
  value: string;
}

export interface RedactPdfResult {
  document: DocumentDetail;
  redacted_regions: number;
  created_copy: boolean;
}

export interface CompressPdfResult {
  document: DocumentDetail;
  old_size: number;
  new_size: number;
  saved_percent: number;
  created_copy: boolean;
}

export interface DiffLine {
  kind: "same" | "added" | "removed" | string;
  left_line: number | null;
  right_line: number | null;
  text: string;
}

export interface DocumentDiffResult {
  left_document: DocumentSummary;
  right_document: DocumentSummary;
  added_lines: number;
  removed_lines: number;
  unchanged_lines: number;
  similarity_percent: number;
  amount_delta: number | null;
  monthly_cost_delta: number | null;
  lines: DiffLine[];
}
