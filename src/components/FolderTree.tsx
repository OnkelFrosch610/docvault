import React, { useState } from "react";
import {
  AlertCircle,
  Bot,
  CalendarClock,
  Camera,
  ChevronDown,
  ChevronRight,
  ClipboardPaste,
  Cpu,
  Edit3,
  FileSignature,
  Files,
  Filter,
  Fingerprint,
  Folder as FolderIcon,
  FolderInput,
  FolderOpen,
  FolderPlus,
  Inbox,
  Lock,
  Mail,
  Palette,
  PanelTop,
  Plus,
  Receipt,
  Sparkles,
  Tag as TagIcon,
  Trash2,
  Unlock,
  Upload,
  Wrench,
  X,
  Zap,
} from "lucide-react";
import { IS_MAC, LOCK_SHORTCUT, SORTER_SHORTCUT } from "../api";
import { getPaletteMeta, getStyleMeta, type DesignConfig } from "../theme";
import type {
  ActiveView,
  AiStatus,
  FolderTreeNode,
  SecurityStatus,
  SmartFolder,
  Tag,
  VaultInfo,
} from "../types";

interface FolderTreeProps {
  tree: FolderTreeNode[];
  smartFolders: SmartFolder[];
  tags: Tag[];
  activeView: ActiveView;
  vaultInfo: VaultInfo | null;
  aiStatus: AiStatus | null;
  securityStatus: SecurityStatus | null;
  design: DesignConfig;
  onSelectView: (view: ActiveView) => void;
  onOpenSmartRules: () => void;
  onUnlockSecrets: () => void;
  onLockVault: () => void;
  onToggleFolderSecret: (folder: FolderTreeNode) => void;
  onCreateFolder: (parentId: number | null) => void;
  onEditFolder: (folder: FolderTreeNode) => void;
  onMoveFolder: (folder: FolderTreeNode) => void;
  onDeleteFolder: (folder: FolderTreeNode) => void;
  onDeleteSmartFolder: (smartFolder: SmartFolder) => void;
  onCreateTag: (name: string) => Promise<void>;
  onDeleteTag: (tag: Tag) => void;
  onDropDocumentsOnFolder: (documentIds: number[], targetFolderId: number | null) => void;
  onSeedDemo: () => void;
  onImportViaDialog: () => void;
  onImportPhotosAsPdf: () => void;
  onImportFromAppleMail: () => void;
  onImportFromClipboard: () => void;
  onToggleSorter: () => void;
  onOpenSettings: () => void;
  onOpenDesignStudio: () => void;
}

export const FolderTree: React.FC<FolderTreeProps> = ({
  tree,
  smartFolders,
  tags,
  activeView,
  vaultInfo,
  aiStatus,
  securityStatus,
  design,
  onSelectView,
  onOpenSmartRules,
  onUnlockSecrets,
  onLockVault,
  onToggleFolderSecret,
  onCreateFolder,
  onEditFolder,
  onMoveFolder,
  onDeleteFolder,
  onDeleteSmartFolder,
  onCreateTag,
  onDeleteTag,
  onDropDocumentsOnFolder,
  onSeedDemo,
  onImportViaDialog,
  onImportPhotosAsPdf,
  onImportFromAppleMail,
  onImportFromClipboard,
  onToggleSorter,
  onOpenSettings,
  onOpenDesignStudio,
}) => {
  const [expanded, setExpanded] = useState<Record<number, boolean>>({});
  const [dragTargetId, setDragTargetId] = useState<number | "inbox" | null>(null);
  const [addingTag, setAddingTag] = useState(false);
  const [newTagName, setNewTagName] = useState("");

  // Collapsible Sidebar Accordion Groups (keeps the sidebar airy & uncluttered!)
  const [foldersOpen, setFoldersOpen] = useState(true);
  const [smartAndTagsOpen, setSmartAndTagsOpen] = useState(false);
  const [toolsOpen, setToolsOpen] = useState(true);

  const isExpanded = (id: number) => expanded[id] ?? true;

  const toggleExpand = (id: number, e: React.MouseEvent) => {
    e.stopPropagation();
    setExpanded((prev) => ({ ...prev, [id]: !(prev[id] ?? true) }));
  };

  const handleDragOver = (target: number | "inbox", e: React.DragEvent) => {
    if (
      e.dataTransfer.types.includes("application/x-docvault-doc-ids") ||
      e.dataTransfer.types.includes("application/x-docvault-doc-id")
    ) {
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      if (dragTargetId !== target) setDragTargetId(target);
    }
  };

  const handleDrop = (targetFolderId: number | null, e: React.DragEvent) => {
    const rawMulti = e.dataTransfer.getData("application/x-docvault-doc-ids");
    const rawSingle = e.dataTransfer.getData("application/x-docvault-doc-id");
    setDragTargetId(null);

    if (rawMulti) {
      e.preventDefault();
      try {
        const parsed = JSON.parse(rawMulti);
        if (Array.isArray(parsed) && parsed.length > 0) {
          onDropDocumentsOnFolder(
            parsed.map(Number).filter((n) => !Number.isNaN(n)),
            targetFolderId,
          );
        }
      } catch {
        // ignore malformed drag payload
      }
      return;
    }

    if (rawSingle) {
      e.preventDefault();
      const docId = Number(rawSingle);
      if (!Number.isNaN(docId)) {
        onDropDocumentsOnFolder([docId], targetFolderId);
      }
    }
  };

  const handleCreateTagSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newTagName.trim();
    if (!trimmed) return;
    try {
      await onCreateTag(trimmed);
      setNewTagName("");
      setAddingTag(false);
    } catch {
      // handled by toast
    }
  };

  const pendingReviewCount =
    (vaultInfo?.inbox_count ?? 0) + (vaultInfo?.suggested_count ?? 0);
  const dueCount = vaultInfo?.due_count ?? 0;
  const trashCount = vaultInfo?.trash_count ?? 0;
  const contractsCount = vaultInfo?.contracts_count ?? 0;
  const contractsUrgent = vaultInfo?.contracts_urgent_count ?? 0;
  const activeRulesCount = vaultInfo?.active_rules_count ?? 0;

  const paletteMeta = getPaletteMeta(design.palette);
  const styleMeta = getStyleMeta(design.style);
  const hasLockedSecrets =
    Boolean(securityStatus) &&
    (securityStatus?.secret_folders_count ?? 0) > 0 &&
    !securityStatus?.secret_unlocked;

  const renderSmartIcon = (icon: string, color: string) => {
    const style = { color };
    if (icon === "alert") return <AlertCircle size={14} style={style} />;
    if (icon === "clock") return <CalendarClock size={14} style={style} />;
    if (icon === "receipt") return <Receipt size={14} style={style} />;
    if (icon === "tag-off") return <TagIcon size={14} style={style} />;
    if (icon === "sparkles") return <Sparkles size={14} style={style} />;
    return <Filter size={14} style={style} />;
  };

  const renderNode = (node: FolderTreeNode) => {
    const selected =
      activeView.kind === "folder" && activeView.folderId === node.id;
    const hasChildren = node.children.length > 0;
    const open = isExpanded(node.id);
    const isDropHighlight = dragTargetId === node.id;

    return (
      <div key={node.id} className="tree-branch">
        <div
          className={`tree-item ${selected ? "active" : ""} ${
            isDropHighlight ? "drop-highlight" : ""
          }`}
          style={{ paddingLeft: `${10 + node.depth * 14}px` }}
          onClick={() => onSelectView({ kind: "folder", folderId: node.id })}
          onDragOver={(e) => handleDragOver(node.id, e)}
          onDragLeave={() => setDragTargetId((prev) => (prev === node.id ? null : prev))}
          onDrop={(e) => handleDrop(node.id, e)}
          title={
            node.description
              ? `${node.relativePath}\nKI-Beschreibung: ${node.description}`
              : node.relativePath
          }
        >
          <button
            type="button"
            className={`tree-chevron ${hasChildren ? "" : "invisible"}`}
            onClick={(e) => toggleExpand(node.id, e)}
            aria-label={open ? "Einklappen" : "Ausklappen"}
          >
            {open ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
          </button>

          <span className="tree-icon">
            {node.is_secret ? (
              securityStatus?.secret_unlocked ? (
                <Unlock size={14} className="secret-icon-unlocked" />
              ) : (
                <Lock size={14} className="secret-icon-locked" />
              )
            ) : selected || open ? (
              <FolderOpen size={15} />
            ) : (
              <FolderIcon size={15} />
            )}
          </span>

          <span className="tree-label">{node.name}</span>

          {node.is_secret && (
            <span
              className="secret-mini-tag"
              title="AES-256-GCM verschlüsselter Secret-Ordner"
            >
              AES
            </span>
          )}

          {node.description && (
            <span className="tree-ai-dot" title={`KI-Stichwörter: ${node.description}`}>
              <Sparkles size={10} />
            </span>
          )}

          {node.document_count > 0 && (
            <span className="tree-count">{node.document_count}</span>
          )}

          <div className="tree-actions" onClick={(e) => e.stopPropagation()}>
            <button
              type="button"
              className="icon-btn-xs"
              title={
                node.is_secret
                  ? "AES-256-GCM Schutz aufheben"
                  : "Als verschlüsselten Secret-Ordner schützen (AES-256-GCM)"
              }
              onClick={() => onToggleFolderSecret(node)}
            >
              {node.is_secret ? <Unlock size={12} /> : <Lock size={12} />}
            </button>
            <button
              type="button"
              className="icon-btn-xs"
              title="Unterordner anlegen"
              onClick={() => onCreateFolder(node.id)}
            >
              <FolderPlus size={12} />
            </button>
            <button
              type="button"
              className="icon-btn-xs"
              title="Umbenennen & Beschreibung bearbeiten"
              onClick={() => onEditFolder(node)}
            >
              <Edit3 size={12} />
            </button>
            <button
              type="button"
              className="icon-btn-xs"
              title="Ordner verschieben"
              onClick={() => onMoveFolder(node)}
            >
              <FolderInput size={12} />
            </button>
            <button
              type="button"
              className="icon-btn-xs danger"
              title="Ordner löschen"
              onClick={() => onDeleteFolder(node)}
            >
              <Trash2 size={12} />
            </button>
          </div>
        </div>

        {hasChildren && open && (
          <div className="tree-children">
            {node.children.map((child) => renderNode(child))}
          </div>
        )}
      </div>
    );
  };

  const isFilterOrTagActive =
    activeView.kind === "smart" ||
    activeView.kind === "tag" ||
    activeView.kind === "trash";

  return (
    <aside className="pane pane-left">
      <div className="sidebar-scroll-area">
        {/* 1. Primary Views */}
        <div className="sidebar-group">
          <div className="sidebar-group-label">Übersicht</div>

          <button
            type="button"
            className={`nav-item ${activeView.kind === "inbox" ? "active" : ""} ${
              dragTargetId === "inbox" ? "drop-highlight" : ""
            }`}
            onClick={() => onSelectView({ kind: "inbox" })}
            onDragOver={(e) => handleDragOver("inbox", e)}
            onDragLeave={() => setDragTargetId((prev) => (prev === "inbox" ? null : prev))}
            onDrop={(e) => handleDrop(null, e)}
          >
            <Inbox size={16} />
            <span className="nav-label">Posteingang</span>
            {pendingReviewCount > 0 && (
              <span className="counter-pill accent">{pendingReviewCount}</span>
            )}
          </button>

          <button
            type="button"
            className={`nav-item ${activeView.kind === "all" ? "active" : ""}`}
            onClick={() => onSelectView({ kind: "all" })}
          >
            <Files size={16} />
            <span className="nav-label">Alle Dokumente</span>
            <span className="counter-pill">{vaultInfo?.total_documents ?? 0}</span>
          </button>

          <button
            type="button"
            className={`nav-item ${activeView.kind === "due" ? "active" : ""}`}
            onClick={() => onSelectView({ kind: "due" })}
          >
            <CalendarClock size={16} />
            <span className="nav-label">Fristen</span>
            {dueCount > 0 && <span className="counter-pill warning">{dueCount}</span>}
          </button>

          <button
            type="button"
            className={`nav-item ${activeView.kind === "contracts" ? "active" : ""}`}
            onClick={() => onSelectView({ kind: "contracts" })}
          >
            <FileSignature size={16} />
            <span className="nav-label">Verträge</span>
            {contractsCount > 0 && (
              <span className={`counter-pill ${contractsUrgent > 0 ? "warning" : ""}`}>
                {contractsCount}
              </span>
            )}
          </button>

          <button
            type="button"
            className={`nav-item ${activeView.kind === "chat" ? "active" : ""}`}
            onClick={() => onSelectView({ kind: "chat" })}
          >
            <Bot size={16} />
            <span className="nav-label">Archiv-Chat</span>
            <span className="counter-pill accent">KI</span>
          </button>
        </div>

        {/* 2. Collapsible Folders */}
        <div className="sidebar-group">
          <div className="sidebar-accordion-row">
            <button
              type="button"
              className="sidebar-accordion-btn"
              onClick={() => setFoldersOpen((v) => !v)}
            >
              {foldersOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
              <span>Ordner</span>
            </button>
            <button
              type="button"
              className="btn-inline-add"
              onClick={() =>
                onCreateFolder(
                  activeView.kind === "folder" ? activeView.folderId : null,
                )
              }
              title={
                activeView.kind === "folder"
                  ? "Neuen Unterordner anlegen"
                  : "Neuen Hauptordner anlegen"
              }
            >
              <Plus size={13} />
              <span>Neu</span>
            </button>
          </div>

          {foldersOpen && (
            <div className="sidebar-accordion-body">
              {hasLockedSecrets && (
                <button
                  type="button"
                  className="secret-unlock-banner"
                  onClick={onUnlockSecrets}
                >
                  <Fingerprint size={14} />
                  <span>
                    {securityStatus?.encrypted_docs_count} geschützte Datei(en) entsperren
                  </span>
                </button>
              )}

              {tree.length === 0 ? (
                <div className="empty-tree-box">
                  <p>Noch keine Ordner angelegt.</p>
                  <button
                    type="button"
                    className="btn btn-secondary btn-xs"
                    onClick={() => onCreateFolder(null)}
                  >
                    <FolderPlus size={13} />
                    <span>Ersten Ordner anlegen</span>
                  </button>
                  <button
                    type="button"
                    className="btn btn-ghost btn-xs"
                    onClick={onSeedDemo}
                  >
                    <Sparkles size={13} />
                    <span>Demo-Daten laden</span>
                  </button>
                </div>
              ) : (
                tree.map((node) => renderNode(node))
              )}
            </div>
          )}
        </div>

        {/* 3. Collapsible Smart Folders, Tags & Trash */}
        <div className="sidebar-group">
          <div className="sidebar-accordion-row">
            <button
              type="button"
              className="sidebar-accordion-btn"
              onClick={() => setSmartAndTagsOpen((v) => !v)}
            >
              {smartAndTagsOpen || isFilterOrTagActive ? (
                <ChevronDown size={13} />
              ) : (
                <ChevronRight size={13} />
              )}
              <span>Ansichten, Tags & Papierkorb</span>
            </button>
            {(smartAndTagsOpen || isFilterOrTagActive) && (
              <button
                type="button"
                className="btn-inline-add"
                onClick={() => setAddingTag((v) => !v)}
                title="Neuen Tag anlegen"
              >
                <Plus size={13} />
                <span>Tag</span>
              </button>
            )}
          </div>

          {(smartAndTagsOpen || isFilterOrTagActive) && (
            <div className="sidebar-accordion-body">
              {smartFolders.length > 0 && (
                <div className="smart-folder-list">
                  {smartFolders.map((sf) => {
                    const active =
                      activeView.kind === "smart" && activeView.smartFolderId === sf.id;
                    return (
                      <div
                        key={sf.id}
                        className={`smart-folder-item ${active ? "active" : ""}`}
                        onClick={() =>
                          onSelectView({ kind: "smart", smartFolderId: sf.id })
                        }
                      >
                        <span className="smart-folder-icon">
                          {renderSmartIcon(sf.icon, sf.color)}
                        </span>
                        <span className="nav-label">{sf.name}</span>
                        <span
                          className={`counter-pill ${
                            sf.filter.action_required_only && sf.document_count > 0
                              ? "warning"
                              : ""
                          }`}
                        >
                          {sf.document_count}
                        </span>
                        <button
                          type="button"
                          className="icon-btn-xs danger tag-del-btn"
                          title={`Ansicht '${sf.name}' löschen`}
                          onClick={(e) => {
                            e.stopPropagation();
                            onDeleteSmartFolder(sf);
                          }}
                        >
                          <X size={11} />
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}

              {addingTag && (
                <form className="inline-tag-form" onSubmit={handleCreateTagSubmit}>
                  <input
                    type="text"
                    className="text-input tag-input-sm"
                    value={newTagName}
                    onChange={(e) => setNewTagName(e.target.value)}
                    placeholder="z. B. Steuer 2026"
                    autoFocus
                  />
                  <button type="submit" className="btn btn-primary btn-xs">
                    OK
                  </button>
                </form>
              )}

              {tags.length > 0 && (
                <div className="sidebar-tag-list">
                  {tags.map((tag) => {
                    const active =
                      activeView.kind === "tag" && activeView.tagId === tag.id;
                    return (
                      <div
                        key={tag.id}
                        className={`sidebar-tag-item ${active ? "active" : ""}`}
                        onClick={() => onSelectView({ kind: "tag", tagId: tag.id })}
                      >
                        <span
                          className="tag-color-dot"
                          style={{ backgroundColor: tag.color }}
                        />
                        <span className="sidebar-tag-name">{tag.name}</span>
                        <span className="tree-count">{tag.document_count}</span>
                        <button
                          type="button"
                          className="icon-btn-xs danger tag-del-btn"
                          title={`Tag '${tag.name}' löschen`}
                          onClick={(e) => {
                            e.stopPropagation();
                            onDeleteTag(tag);
                          }}
                        >
                          <X size={11} />
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}

              <button
                type="button"
                className={`nav-item nav-item-subtle ${
                  activeView.kind === "trash" ? "active" : ""
                }`}
                onClick={() => onSelectView({ kind: "trash" })}
              >
                <Trash2 size={15} />
                <span className="nav-label">Papierkorb</span>
                {trashCount > 0 && (
                  <span className="counter-pill danger">{trashCount}</span>
                )}
              </button>
            </div>
          )}
        </div>

        {/* 4. Werkzeuge & Aktionen (Moved cleanly out of main UI into Left Sidebar!) */}
        <div className="sidebar-group">
          <div className="sidebar-accordion-row">
            <button
              type="button"
              className="sidebar-accordion-btn"
              onClick={() => setToolsOpen((v) => !v)}
            >
              {toolsOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
              <Wrench size={11} />
              <span>Werkzeuge & Import</span>
            </button>
          </div>

          {toolsOpen && (
            <div className="sidebar-accordion-body">
              <button
                type="button"
                className="nav-item nav-item-tool"
                onClick={onImportViaDialog}
              >
                <Upload size={15} />
                <span className="nav-label">Dateien importieren</span>
              </button>

              <button
                type="button"
                className="nav-item nav-item-tool"
                onClick={onImportPhotosAsPdf}
              >
                <Camera size={15} />
                <span className="nav-label">Beleg-Foto als PDF</span>
              </button>

              {IS_MAC && (
                <button
                  type="button"
                  className="nav-item nav-item-tool"
                  onClick={onImportFromAppleMail}
                >
                  <Mail size={15} />
                  <span className="nav-label">Apple Mail importieren</span>
                </button>
              )}

              <button
                type="button"
                className="nav-item nav-item-tool"
                onClick={onImportFromClipboard}
              >
                <ClipboardPaste size={15} />
                <span className="nav-label">Zwischenablage einwerfen</span>
              </button>

              <button
                type="button"
                className="nav-item nav-item-tool"
                onClick={onOpenSmartRules}
              >
                <Zap size={15} />
                <span className="nav-label">Smart Rules</span>
                {activeRulesCount > 0 && (
                  <span className="counter-pill">{activeRulesCount}</span>
                )}
              </button>

              <button
                type="button"
                className="nav-item nav-item-tool"
                onClick={onToggleSorter}
                title={`Schwebende Schnell-Ablage öffnen (${SORTER_SHORTCUT})`}
              >
                <PanelTop size={15} />
                <span className="nav-label">Sorter-Dropzone</span>
                <kbd className="sidebar-kbd">{SORTER_SHORTCUT}</kbd>
              </button>

              <button
                type="button"
                className="nav-item nav-item-tool"
                onClick={hasLockedSecrets ? onUnlockSecrets : onLockVault}
                title={
                  hasLockedSecrets
                    ? "Verschlüsselte Secret-Ordner entsperren"
                    : `Tresor sperren (${LOCK_SHORTCUT})`
                }
              >
                {hasLockedSecrets ? <Unlock size={15} /> : <Lock size={15} />}
                <span className="nav-label">
                  {hasLockedSecrets ? "Secrets entsperren" : "Tresor sperren"}
                </span>
                {!hasLockedSecrets && <kbd className="sidebar-kbd">{LOCK_SHORTCUT}</kbd>}
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Grounded Sidebar Footer: Design Studio & Local AI Settings */}
      <div className="sidebar-footer sidebar-footer-dock">
        <button
          type="button"
          className="sidebar-dock-btn"
          onClick={onOpenDesignStudio}
          title="Farben, Themen & Styling-Varianten live anpassen"
        >
          <span
            className="dock-color-swatch"
            style={{ background: paletteMeta.preview[3] }}
          />
          <div className="dock-btn-copy">
            <strong>Design & Styling</strong>
            <span>
              {paletteMeta.name} · {styleMeta.name}
            </span>
          </div>
          <Palette size={14} className="muted-icon" />
        </button>

        <button
          type="button"
          className="sidebar-dock-btn"
          onClick={onOpenSettings}
          title={aiStatus?.message ?? "Lokale KI, Tresor, Backup & Sicherheit"}
        >
          <span
            className={`status-dot ${
              aiStatus?.active_mode === "ollama" ? "online" : "fallback"
            }`}
          />
          <div className="dock-btn-copy">
            <strong>KI & Einstellungen</strong>
            <span>
              {aiStatus?.active_mode === "ollama"
                ? `Ollama · ${aiStatus.configured_model}`
                : "Regel-Fallback (lokal)"}
            </span>
          </div>
          <Cpu size={14} className="muted-icon" />
        </button>
      </div>
    </aside>
  );
};
