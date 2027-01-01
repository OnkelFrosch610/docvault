use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub disk_path: String,
    pub description: String,
    pub is_secret: bool,
    pub document_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub document_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentNote {
    pub id: i64,
    pub document_id: i64,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkedDocument {
    pub link_id: i64,
    pub document_id: i64,
    pub file_name: String,
    pub folder_path: Option<String>,
    pub doc_date: Option<String>,
    pub sender: Option<String>,
    pub asn: Option<i64>,
    pub relation_label: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartFolderFilter {
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub tag_id: Option<i64>,
    #[serde(default)]
    pub without_tags: bool,
    #[serde(default)]
    pub has_due_date: bool,
    #[serde(default)]
    pub due_within_days: Option<i64>,
    #[serde(default)]
    pub action_required_only: bool,
    #[serde(default)]
    pub date_from: Option<String>,
    #[serde(default)]
    pub date_to: Option<String>,
    #[serde(default)]
    pub sender: Option<String>,
    #[serde(default)]
    pub has_asn: bool,
    #[serde(default)]
    pub unpaid_only: bool,
    #[serde(default)]
    pub contracts_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartFolder {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub filter: SmartFolderFilter,
    pub document_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSummary {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub folder_path: Option<String>,
    pub file_name: String,
    pub disk_path: String,
    pub mime_type: String,
    pub file_size: i64,
    pub sha256: String,
    pub doc_date: Option<String>,
    pub due_date: Option<String>,
    pub due_label: Option<String>,
    pub sender: Option<String>,
    pub summary: Option<String>,
    pub action_item: Option<String>,
    pub action_type: Option<String>,
    pub asn: Option<i64>,
    pub deleted_at: Option<String>,
    // Paket 2: Invoice & Finance
    pub invoice_amount: Option<f64>,
    pub invoice_currency: Option<String>,
    pub invoice_vat_amount: Option<f64>,
    pub invoice_iban: Option<String>,
    pub invoice_bic: Option<String>,
    pub invoice_recipient: Option<String>,
    pub invoice_reference: Option<String>,
    pub invoice_number: Option<String>,
    pub payment_status: String,
    // Paket 2: Contract & Cancellation Tracker
    pub is_contract: bool,
    pub contract_start: Option<String>,
    pub contract_end: Option<String>,
    pub notice_period_days: Option<i64>,
    pub auto_renewal_months: Option<i64>,
    pub cancel_by_date: Option<String>,
    pub contract_monthly_cost: Option<f64>,
    pub is_encrypted: bool,
    pub status: String,
    pub needs_ocr: bool,
    pub tags: Vec<Tag>,
    pub created_at: String,
    pub updated_at: String,
    pub pending_suggestion: Option<AiSuggestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentDetail {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub folder_path: Option<String>,
    pub file_name: String,
    pub disk_path: String,
    pub mime_type: String,
    pub file_size: i64,
    pub sha256: String,
    pub extracted_text: String,
    pub doc_date: Option<String>,
    pub due_date: Option<String>,
    pub due_label: Option<String>,
    pub sender: Option<String>,
    pub summary: Option<String>,
    pub action_item: Option<String>,
    pub action_type: Option<String>,
    pub asn: Option<i64>,
    pub deleted_at: Option<String>,
    // Paket 2: Invoice & Finance
    pub invoice_amount: Option<f64>,
    pub invoice_currency: Option<String>,
    pub invoice_vat_amount: Option<f64>,
    pub invoice_iban: Option<String>,
    pub invoice_bic: Option<String>,
    pub invoice_recipient: Option<String>,
    pub invoice_reference: Option<String>,
    pub invoice_number: Option<String>,
    pub payment_status: String,
    // Paket 2: Contract & Cancellation Tracker
    pub is_contract: bool,
    pub contract_start: Option<String>,
    pub contract_end: Option<String>,
    pub notice_period_days: Option<i64>,
    pub auto_renewal_months: Option<i64>,
    pub cancel_by_date: Option<String>,
    pub contract_monthly_cost: Option<f64>,
    pub is_encrypted: bool,
    pub status: String,
    pub needs_ocr: bool,
    pub tags: Vec<Tag>,
    pub notes: Vec<DocumentNote>,
    pub linked_documents: Vec<LinkedDocument>,
    pub created_at: String,
    pub updated_at: String,
    pub latest_suggestion: Option<AiSuggestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSuggestion {
    pub id: i64,
    pub document_id: i64,
    pub suggested_folder_id: Option<i64>,
    pub suggested_folder_path: Option<String>,
    pub suggested_file_name: Option<String>,
    pub suggested_due_date: Option<String>,
    pub suggested_due_label: Option<String>,
    pub suggested_tags: Vec<String>,
    pub suggested_summary: Option<String>,
    pub suggested_action_item: Option<String>,
    pub suggested_action_type: Option<String>,
    pub confidence: f64,
    pub doc_date: Option<String>,
    pub sender: Option<String>,
    pub reasoning: String,
    pub source: String,
    pub decision: String,
    pub created_at: String,
    pub decided_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResultItem {
    pub document: DocumentSummary,
    pub snippet: String,
    pub rank: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportReport {
    pub imported: Vec<DocumentSummary>,
    pub duplicates: Vec<ImportSkippedItem>,
    pub ignored_images: Vec<ImportSkippedItem>,
    pub unsupported: Vec<ImportSkippedItem>,
    pub errors: Vec<ImportSkippedItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportSkippedItem {
    pub file_name: String,
    pub reason: String,
    pub existing_document_id: Option<i64>,
}

/// Exact structured JSON contract expected from local Ollama or fallback classifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiClassificationOutput {
    pub suggested_folder_id: Option<i64>,
    pub confidence: f64,
    pub doc_date: Option<String>,
    pub sender: Option<String>,
    pub reasoning: String,
    #[serde(default)]
    pub suggested_file_name: Option<String>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub due_label: Option<String>,
    #[serde(default)]
    pub suggested_tags: Vec<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub action_item: Option<String>,
    #[serde(default)]
    pub action_type: Option<String>,
    #[serde(default)]
    pub invoice_amount: Option<f64>,
    #[serde(default)]
    pub invoice_vat_amount: Option<f64>,
    #[serde(default)]
    pub invoice_iban: Option<String>,
    #[serde(default)]
    pub invoice_bic: Option<String>,
    #[serde(default)]
    pub invoice_recipient: Option<String>,
    #[serde(default)]
    pub invoice_reference: Option<String>,
    #[serde(default)]
    pub invoice_number: Option<String>,
    #[serde(default)]
    pub is_contract: Option<bool>,
    #[serde(default)]
    pub contract_start: Option<String>,
    #[serde(default)]
    pub contract_end: Option<String>,
    #[serde(default)]
    pub notice_period_days: Option<i64>,
    #[serde(default)]
    pub auto_renewal_months: Option<i64>,
    #[serde(default)]
    pub contract_monthly_cost: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSettings {
    pub ollama_url: String,
    pub ollama_model: String,
    pub confidence_threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiStatus {
    pub ollama_reachable: bool,
    pub active_mode: String,
    pub ollama_url: String,
    pub configured_model: String,
    pub available_models: Vec<String>,
    pub confidence_threshold: f64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultInfo {
    pub base_dir: String,
    pub vault_root: String,
    pub db_path: String,
    pub hot_folder_path: Option<String>,
    pub inbox_count: i64,
    pub suggested_count: i64,
    pub filed_count: i64,
    pub due_count: i64,
    pub trash_count: i64,
    pub action_required_count: i64,
    pub unpaid_count: i64,
    pub contracts_count: i64,
    pub contracts_urgent_count: i64,
    pub active_rules_count: i64,
    pub embedded_documents_count: i64,
    pub total_documents: i64,
    pub total_folders: i64,
    pub journal_mode: String,
    pub ocr_provider: String,
    pub learned_examples_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncVaultReport {
    pub folders_added: usize,
    pub documents_imported: usize,
    pub duplicates_skipped: usize,
    pub missing_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupResult {
    pub backup_dir: String,
    pub files_copied: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentQaResponse {
    pub answer: String,
    pub source: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchClassifyResult {
    pub processed: usize,
    pub suggestions_created: usize,
    pub used_source: String,
    pub suggestions: Vec<AiSuggestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchSuggestionDecision {
    pub suggestion_id: i64,
    pub decision: String,
    pub override_folder_id: Option<i64>,
    #[serde(default)]
    pub apply_rename: bool,
    #[serde(default)]
    pub custom_file_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchOperationFailure {
    pub id: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchApplyResult {
    pub succeeded: Vec<DocumentSummary>,
    pub failed: Vec<BatchOperationFailure>,
}

// =========================================================================
// Paket 2 Models: Finance/GiroCode, Tax CSV, Contracts, Smart Rules, RAG
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GiroCodePayload {
    pub svg: String,
    pub payload: String,
    pub iban: String,
    pub iban_formatted: String,
    pub iban_valid: bool,
    pub bic: Option<String>,
    pub recipient: String,
    pub amount: Option<f64>,
    pub currency: String,
    pub reference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxExportReport {
    pub files_exported: usize,
    pub total_amount: f64,
    pub total_vat: f64,
    pub unpaid_count: usize,
    pub csv_included: bool,
    pub zip_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractOverview {
    pub contracts: Vec<DocumentSummary>,
    pub total_monthly_cost: f64,
    pub total_yearly_cost: f64,
    pub urgent_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadlineAlertItem {
    pub document_id: i64,
    pub file_name: String,
    pub kind: String,
    pub date: String,
    pub days_remaining: i64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadlineCheckReport {
    pub alerts: Vec<DeadlineAlertItem>,
    pub notification_sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartRule {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    pub priority: i64,
    pub match_mode: String,
    pub match_filename: String,
    pub match_text: String,
    pub match_sender: String,
    pub match_extension: String,
    pub target_folder_id: Option<i64>,
    pub target_folder_path: Option<String>,
    pub set_sender: Option<String>,
    pub add_tag_ids: Vec<i64>,
    pub rename_pattern: Option<String>,
    pub set_action_type: Option<String>,
    pub set_action_item: Option<String>,
    pub assign_asn: bool,
    pub times_applied: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SmartRuleInput {
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub match_mode: Option<String>,
    #[serde(default)]
    pub match_filename: Option<String>,
    #[serde(default)]
    pub match_text: Option<String>,
    #[serde(default)]
    pub match_sender: Option<String>,
    #[serde(default)]
    pub match_extension: Option<String>,
    #[serde(default)]
    pub target_folder_id: Option<i64>,
    #[serde(default)]
    pub set_sender: Option<String>,
    #[serde(default)]
    pub add_tag_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub rename_pattern: Option<String>,
    #[serde(default)]
    pub set_action_type: Option<String>,
    #[serde(default)]
    pub set_action_item: Option<String>,
    #[serde(default)]
    pub assign_asn: Option<bool>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleAppliedHit {
    pub document_id: i64,
    pub file_name: String,
    pub rule_id: i64,
    pub rule_name: String,
    pub target_folder_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleRunReport {
    pub evaluated: usize,
    pub matched: usize,
    pub hits: Vec<RuleAppliedHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticIndexReport {
    pub indexed: usize,
    pub skipped: usize,
    pub total_documents: usize,
    pub model: String,
    pub used_ollama: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HybridSearchResultItem {
    pub document: DocumentSummary,
    pub snippet: String,
    pub score: f64,
    pub similarity: f64,
    pub match_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarDocumentHit {
    pub document: DocumentSummary,
    pub similarity: f64,
    pub relation_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveChatTurn {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSourceDoc {
    pub document_id: i64,
    pub file_name: String,
    pub folder_path: Option<String>,
    pub doc_date: Option<String>,
    pub sender: Option<String>,
    pub invoice_amount: Option<f64>,
    pub asn: Option<i64>,
    pub similarity: f64,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveChatResponse {
    pub answer: String,
    pub sources: Vec<ChatSourceDoc>,
    pub source_mode: String,
    pub model: String,
    pub total_scanned: usize,
    pub computed_sum: Option<f64>,
}

// =========================================================================
// Paket 3 Models: Touch ID & AES-256-GCM Security, Redaction, Compression, Diff
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityStatus {
    pub biometric_available: bool,
    pub biometric_label: String,
    pub vault_lock_enabled: bool,
    pub app_locked: bool,
    pub secret_unlocked: bool,
    pub secret_folders_count: i64,
    pub encrypted_docs_count: i64,
    pub has_pin: bool,
    pub global_shortcut: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactionBoxInput {
    pub page_number: i32,
    pub x_pct: f64,
    pub y_pct: f64,
    pub w_pct: f64,
    pub h_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensitiveTermHit {
    pub category: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactPdfResult {
    pub document: DocumentDetail,
    pub redacted_regions: i32,
    pub created_copy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressPdfResult {
    pub document: DocumentDetail,
    pub old_size: i64,
    pub new_size: i64,
    pub saved_percent: f64,
    pub created_copy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: String,
    pub left_line: Option<usize>,
    pub right_line: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentDiffResult {
    pub left_document: DocumentSummary,
    pub right_document: DocumentSummary,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub unchanged_lines: usize,
    pub similarity_percent: f64,
    pub amount_delta: Option<f64>,
    pub monthly_cost_delta: Option<f64>,
    pub lines: Vec<DiffLine>,
}
