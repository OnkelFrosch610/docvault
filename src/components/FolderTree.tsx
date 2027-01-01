import React, { useState } from "react";
import {
  AlertCircle,
  Bot,
  CalendarClock,
  ChevronDown,
  ChevronRight,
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
  Plus,
  Receipt,
  Sparkles,
  Tag as TagIcon,
  Trash2,
  Unlock,
  X,
  Zap,
} from "lucide-react";
import type {
  ActiveView,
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
  securityStatus: SecurityStatus | null;
  onSelectView: (view: ActiveView) => void;
  onOpenSmartRules: () => void;
  onUnlockSecrets: () => void;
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
}

export const FolderTree: React.FC<FolderTreeProps> = ({
  tree,
  smartFolders,
  tags,
  activeView,
  vaultInfo,
  securityStatus,
  onSelectView,
  onOpenSmartRules,
  onUnlockSecrets,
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
}) => {
  const [expanded, setExpanded] = useState<Record<number, boolean>>({});
  const [dragTargetId, setDragTargetId] = useState<number | "inbox" | null>(null);
  const [addingTag, setAddingTag] = useState(false);
  const [newTagName, setNewTagName] = useState("");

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

    if (!rawSingle) return;
    e.preventDefault();
    const docId = Number(rawSingle);
    if (!Number.isNaN(docId)) {
      onDropDocumentsOnFolder([docId], targetFolderId);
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
          style={{ paddingLeft: `${10 + node.depth * 16}px` }}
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
            {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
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
              <Sparkles size={11} />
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
                  : "Als verschlüsselten Secret-Ordner schützen (Touch ID + AES-256-GCM)"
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
              <FolderPlus size={13} />
            </button>
            <button
              type="button"
              className="icon-btn-xs"
              title="Umbenennen & Beschreibung bearbeiten"
              onClick={() => onEditFolder(node)}
            >
              <Edit3 size={13} />
            </button>
            <button
              type="button"
              className="icon-btn-xs"
              title="Ordner verschieben"
              onClick={() => onMoveFolder(node)}
            >
              <FolderInput size={13} />
            </button>
            <button
              type="button"
              className="icon-btn-xs danger"
              title="Ordner löschen"
              onClick={() => onDeleteFolder(node)}
            >
              <Trash2 size={13} />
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

  return (
    <aside className="pane pane-left">
      <div className="sidebar-section">
        <div className="sidebar-section-title">Ansichten</div>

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
          <span className="nav-label">Posteingang & Prüfung</span>
          <span
            className={`counter-pill ${pendingReviewCount > 0 ? "accent" : ""}`}
          >
            {pendingReviewCount}
          </span>
        </button>

        <button
          type="button"
          className={`nav-item ${activeView.kind === "due" ? "active" : ""}`}
          onClick={() => onSelectView({ kind: "due" })}
        >
          <CalendarClock size={16} />
          <span className="nav-label">Anstehende Fristen</span>
          <span className={`counter-pill ${dueCount > 0 ? "warning" : ""}`}>
            {dueCount}
          </span>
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
          className={`nav-item ${activeView.kind === "chat" ? "active" : ""}`}
          onClick={() => onSelectView({ kind: "chat" })}
          title="Fragen ans gesamte Dokumentenarchiv mit klickbaren Quellen (100 % lokal)"
        >
          <Bot size={16} />
          <span className="nav-label">Archiv-Chat (KI)</span>
          <span className="counter-pill accent">RAG</span>
        </button>

        <button
          type="button"
          className={`nav-item ${activeView.kind === "contracts" ? "active" : ""}`}
          onClick={() => onSelectView({ kind: "contracts" })}
          title="Verträge, monatliche Fixkosten & Kündigungsfristen im Überblick"
        >
          <FileSignature size={16} />
          <span className="nav-label">Verträge & Kündigungen</span>
          <span
            className={`counter-pill ${contractsUrgent > 0 ? "warning" : ""}`}
          >
            {contractsCount}
          </span>
        </button>

        <button
          type="button"
          className="nav-item"
          onClick={onOpenSmartRules}
          title="Deterministische Wenn-Dann-Regeln verwalten (sortieren in Millisekunden ohne KI)"
        >
          <Zap size={16} />
          <span className="nav-label">Smart Rules</span>
          <span className="counter-pill">{activeRulesCount}</span>
        </button>

        <button
          type="button"
          className={`nav-item ${activeView.kind === "trash" ? "active" : ""}`}
          onClick={() => onSelectView({ kind: "trash" })}
          title="Gelöschte Dokumente sicher wiederherstellen oder endgültig entfernen"
        >
          <Trash2 size={16} />
          <span className="nav-label">Papierkorb</span>
          <span className={`counter-pill ${trashCount > 0 ? "danger" : ""}`}>
            {trashCount}
          </span>
        </button>
      </div>

      {smartFolders.length > 0 && (
        <>
          <div className="sidebar-divider" />
          <div className="sidebar-section sidebar-smart-section">
            <div className="sidebar-section-title">Gespeicherte Ansichten</div>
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
                    title={`Gespeicherte Ansicht: ${sf.name}`}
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
          </div>
        </>
      )}

      <div className="sidebar-divider" />

      <div className="sidebar-section sidebar-folders">
        <div className="sidebar-section-header">
          <span className="sidebar-section-title">Ordner</span>
          <button
            type="button"
            className="btn-inline-add"
            onClick={() => onCreateFolder(null)}
            title="Neuen Hauptordner anlegen"
          >
            <Plus size={14} />
            <span>Neu</span>
          </button>
        </div>

        <div className="folder-tree-scroll">
          {securityStatus &&
            securityStatus.secret_folders_count > 0 &&
            !securityStatus.secret_unlocked && (
              <button
                type="button"
                className="secret-unlock-banner"
                onClick={onUnlockSecrets}
              >
                <Fingerprint size={14} />
                <span>
                  {securityStatus.encrypted_docs_count} geschützte Datei(en) per Touch ID entsperren
                </span>
              </button>
            )}

          {tree.length === 0 ? (
            <div className="empty-tree-box">
              <p>Noch keine Ordner angelegt.</p>
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={() => onCreateFolder(null)}
              >
                <FolderPlus size={14} />
                Ersten Ordner anlegen
              </button>
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={onSeedDemo}
              >
                <Sparkles size={14} />
                Demo-Ordner & Beispieldaten
              </button>
            </div>
          ) : (
            tree.map((node) => renderNode(node))
          )}

          {/* Compact Tags Section */}
          <div className="sidebar-tags-block">
            <div className="sidebar-section-header">
              <span className="sidebar-section-title">Tags</span>
              <button
                type="button"
                className="btn-inline-add"
                onClick={() => setAddingTag((v) => !v)}
                title="Neuen Tag anlegen (z. B. Steuer 2026)"
              >
                <Plus size={13} />
                <span>Neu</span>
              </button>
            </div>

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

            {tags.length === 0 ? (
              <div className="empty-tags-hint">
                Noch keine Tags (z. B. „Steuer 2026“, „Garantie“).
              </div>
            ) : (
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
                      <TagIcon size={12} className="muted-icon" />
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
          </div>
        </div>
      </div>

      <div className="sidebar-footer">
        <button
          type="button"
          className="btn btn-primary btn-full"
          onClick={() =>
            onCreateFolder(
              activeView.kind === "folder" ? activeView.folderId : null,
            )
          }
        >
          <Plus size={15} />
          <span>
            {activeView.kind === "folder" ? "Neuer Unterordner" : "Neuer Ordner"}
          </span>
        </button>
      </div>
    </aside>
  );
};
