import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  Bell,
  Bot,
  CalendarClock,
  Camera,
  ClipboardPaste,
  Cpu,
  Database,
  FileSignature,
  FileText,
  Files,
  Filter,
  Fingerprint,
  Folder as FolderIcon,
  FolderPlus,
  Inbox,
  Lock,
  Mail,
  Moon,
  PanelTop,
  Play,
  RefreshCw,
  Search,
  Settings,
  Sparkles,
  Sun,
  Tag as TagIcon,
  Trash2,
  Upload,
  X,
  Zap,
} from "lucide-react";
import { api, formatAsn } from "../api";
import type {
  ActiveView,
  AiStatus,
  FolderTreeNode,
  SearchResultItem,
  SmartFolder,
  Tag,
  VaultInfo,
} from "../types";

interface CommandPaletteProps {
  open: boolean;
  flatFolders: FolderTreeNode[];
  smartFolders: SmartFolder[];
  tags: Tag[];
  vaultInfo: VaultInfo | null;
  aiStatus: AiStatus | null;
  theme: "light" | "dark";
  onClose: () => void;
  onSelectView: (view: ActiveView) => void;
  onOpenDocument: (documentId: number, fileName: string) => void;
  onImportViaDialog: () => void;
  onImportPhotosAsPdf: () => void;
  onImportFromClipboard: () => void;
  onImportFromAppleMail: () => void;
  onToggleSorter: () => void;
  onLockVault: () => void;
  onUnlockSecrets: () => void;
  onCreateFolder: () => void;
  onClassifyInbox: () => void;
  onOpenSmartRules: () => void;
  onRunSmartRules: () => void;
  onRebuildSemanticIndex: () => void;
  onCheckDeadlines: () => void;
  onToggleOllama: () => void;
  onSyncVault: () => void;
  onOpenSettings: () => void;
  onToggleTheme: () => void;
}

interface PaletteItem {
  id: string;
  group: string;
  label: string;
  subtitle?: string;
  badge?: string;
  icon: React.ReactNode;
  run: () => void;
}

export const CommandPalette: React.FC<CommandPaletteProps> = ({
  open,
  flatFolders,
  smartFolders,
  tags,
  vaultInfo,
  aiStatus,
  theme,
  onClose,
  onSelectView,
  onOpenDocument,
  onImportViaDialog,
  onImportPhotosAsPdf,
  onImportFromClipboard,
  onImportFromAppleMail,
  onToggleSorter,
  onLockVault,
  onUnlockSecrets,
  onCreateFolder,
  onClassifyInbox,
  onOpenSmartRules,
  onRunSmartRules,
  onRebuildSemanticIndex,
  onCheckDeadlines,
  onToggleOllama,
  onSyncVault,
  onOpenSettings,
  onToggleTheme,
}) => {
  const inputRef = useRef<HTMLInputElement | null>(null);
  const [query, setQuery] = useState("");
  const [docHits, setDocHits] = useState<SearchResultItem[]>([]);
  const [searchingDocs, setSearchingDocs] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setDocHits([]);
    setActiveIndex(0);
    setTimeout(() => inputRef.current?.focus(), 10);
  }, [open]);

  // Live debounced FTS5 / ASN document search
  useEffect(() => {
    if (!open) return;
    const trimmed = query.trim();
    if (trimmed.length < 2) {
      setDocHits([]);
      setSearchingDocs(false);
      return;
    }

    let cancelled = false;
    setSearchingDocs(true);
    const timer = setTimeout(() => {
      api
        .searchDocuments({ query: trimmed })
        .then((res) => {
          if (!cancelled) {
            setDocHits(res.slice(0, 8));
            setSearchingDocs(false);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setDocHits([]);
            setSearchingDocs(false);
          }
        });
    }, 110);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [open, query]);

  const items = useMemo<PaletteItem[]>(() => {
    const q = query.trim().toLowerCase();
    const matches = (text: string) => !q || text.toLowerCase().includes(q);
    const list: PaletteItem[] = [];

    // 1. Live matching documents (when query typed)
    for (const hit of docHits) {
      const d = hit.document;
      const asnStr = formatAsn(d.asn);
      const subParts = [
        asnStr,
        d.sender,
        d.folder_path ? `/${d.folder_path}` : "Posteingang",
        d.doc_date,
      ].filter(Boolean);

      list.push({
        id: `doc-${d.id}`,
        group: "Dokumente",
        label: d.file_name,
        subtitle: subParts.join(" · "),
        badge: d.action_item && d.action_type !== "archive" ? d.action_item : undefined,
        icon: <FileText size={15} />,
        run: () => onOpenDocument(d.id, d.file_name),
      });
    }

    // 2. Quick Actions
    const actions: PaletteItem[] = [
      {
        id: "act-import",
        group: "Aktionen",
        label: "Dokumente importieren…",
        subtitle: "PDF, Office, Text oder Tabellen lokal in den Tresor laden",
        icon: <Upload size={15} />,
        run: onImportViaDialog,
      },
      {
        id: "act-sorter",
        group: "Aktionen",
        label: "Menüleisten-Sorter (Schnell-Ablage) öffnen",
        subtitle: "Schwebende Dropzone (Globaler Shortcut: ⌥⇧D)",
        icon: <PanelTop size={15} />,
        run: onToggleSorter,
      },
      {
        id: "act-clipboard",
        group: "Aktionen",
        label: "Aus Zwischenablage importieren (Screenshot / Text)",
        subtitle: "macOS-Screenshot direkt als PDF oder kopierten Text ablegen",
        icon: <ClipboardPaste size={15} />,
        run: onImportFromClipboard,
      },
      {
        id: "act-apple-mail",
        group: "Aktionen",
        label: "Aus Apple Mail importieren (.eml + Anhänge)",
        subtitle: "Markierte Mails oder Postfach lokal aus Apple Mail holen",
        icon: <Mail size={15} />,
        run: onImportFromAppleMail,
      },
      {
        id: "act-lock-vault",
        group: "Aktionen",
        label: "Tresor & Secret-Ordner sperren",
        subtitle: "Sperrt verschlüsselte Ordner & aktiviert Tresor-Sperre (⌘⇧L)",
        icon: <Lock size={15} />,
        run: onLockVault,
      },
      {
        id: "act-unlock-secrets",
        group: "Aktionen",
        label: "Secret-Ordner per Touch ID entsperren",
        subtitle: "AES-256-GCM geschützte Ordner temporär im RAM freigeben",
        icon: <Fingerprint size={15} />,
        run: onUnlockSecrets,
      },
      {
        id: "act-photo-scan",
        group: "Aktionen",
        label: "Kassenbon / Foto scannen (PDF + Vision)…",
        subtitle: "Bilddatei (.jpg/.png/.heic) in PDF umwandeln & lokal importieren",
        icon: <Camera size={15} />,
        run: onImportPhotosAsPdf,
      },
      {
        id: "act-smart-rules",
        group: "Aktionen",
        label: "Smart Rules verwalten (Wenn-Dann-Regeln)…",
        subtitle: `${vaultInfo?.active_rules_count ?? 0} aktive Regel(n)`,
        icon: <Zap size={15} />,
        run: onOpenSmartRules,
      },
      {
        id: "act-run-rules",
        group: "Aktionen",
        label: "Smart Rules jetzt auf Posteingang anwenden",
        subtitle: "Deterministische Sortierung in Millisekunden ohne KI-Wartezeit",
        icon: <Play size={15} />,
        run: onRunSmartRules,
      },
      {
        id: "act-reindex",
        group: "Aktionen",
        label: "Semantik-Index aktualisieren (Hybrid Search & RAG)",
        subtitle: `${vaultInfo?.embedded_documents_count ?? 0}/${vaultInfo?.total_documents ?? 0} Dokumente indexiert`,
        icon: <Database size={15} />,
        run: onRebuildSemanticIndex,
      },
      {
        id: "act-deadlines",
        group: "Aktionen",
        label: "Vertrags- & Zahlungsfristen prüfen (macOS Erinnerung)",
        icon: <Bell size={15} />,
        run: onCheckDeadlines,
      },
      {
        id: "act-new-folder",
        group: "Aktionen",
        label: "Neuen Ordner anlegen…",
        subtitle: "Echten Ordner inkl. KI-Beschreibung erstellen",
        icon: <FolderPlus size={15} />,
        run: onCreateFolder,
      },
      {
        id: "act-classify-inbox",
        group: "Aktionen",
        label: "Posteingang mit lokaler KI prüfen",
        subtitle: `${vaultInfo?.inbox_count ?? 0} Dokument(e) im Status Inbox`,
        icon: <Sparkles size={15} />,
        run: onClassifyInbox,
      },
      {
        id: "act-ollama",
        group: "Aktionen",
        label:
          aiStatus?.active_mode === "ollama"
            ? "Lokales Ollama stoppen"
            : "Lokales Ollama starten",
        subtitle: aiStatus?.configured_model ?? "gemma3:4b",
        icon: <Cpu size={15} />,
        run: onToggleOllama,
      },
      {
        id: "act-sync",
        group: "Aktionen",
        label: "Finder-Abgleich ausführen",
        subtitle: "Neue Dateien & Ordner aus dem Tresor-Verzeichnis einlesen",
        icon: <RefreshCw size={15} />,
        run: onSyncVault,
      },
      {
        id: "act-settings",
        group: "Aktionen",
        label: "KI-, Backup- & Tresor-Einstellungen öffnen",
        icon: <Settings size={15} />,
        run: onOpenSettings,
      },
      {
        id: "act-theme",
        group: "Aktionen",
        label: theme === "dark" ? "Helles Design aktivieren" : "Dunkles Design aktivieren",
        icon: theme === "dark" ? <Sun size={15} /> : <Moon size={15} />,
        run: onToggleTheme,
      },
    ];

    for (const act of actions) {
      if (matches(`${act.label} ${act.subtitle ?? ""}`)) {
        list.push(act);
      }
    }

    // 3. Built-in Views & Smart Folders
    const views: PaletteItem[] = [
      {
        id: "view-inbox",
        group: "Ansichten",
        label: "Posteingang & Prüfung",
        badge: String((vaultInfo?.inbox_count ?? 0) + (vaultInfo?.suggested_count ?? 0)),
        icon: <Inbox size={15} />,
        run: () => onSelectView({ kind: "inbox" }),
      },
      {
        id: "view-due",
        group: "Ansichten",
        label: "Anstehende Fristen",
        badge: String(vaultInfo?.due_count ?? 0),
        icon: <CalendarClock size={15} />,
        run: () => onSelectView({ kind: "due" }),
      },
      {
        id: "view-all",
        group: "Ansichten",
        label: "Alle Dokumente",
        badge: String(vaultInfo?.total_documents ?? 0),
        icon: <Files size={15} />,
        run: () => onSelectView({ kind: "all" }),
      },
      {
        id: "view-chat",
        group: "Ansichten",
        label: "Archiv-Chat (Chat mit meinen Dokumenten)",
        subtitle: "Fragen ans gesamte Archiv mit klickbaren Quellen",
        badge: "RAG",
        icon: <Bot size={15} />,
        run: () => onSelectView({ kind: "chat" }),
      },
      {
        id: "view-contracts",
        group: "Ansichten",
        label: "Verträge & Kündigungsfristen",
        badge: String(vaultInfo?.contracts_count ?? 0),
        icon: <FileSignature size={15} />,
        run: () => onSelectView({ kind: "contracts" }),
      },
      {
        id: "view-trash",
        group: "Ansichten",
        label: "Papierkorb",
        subtitle: "Gelöschte Dokumente wiederherstellen oder endgültig entfernen",
        badge: String(vaultInfo?.trash_count ?? 0),
        icon: <Trash2 size={15} />,
        run: () => onSelectView({ kind: "trash" }),
      },
      ...smartFolders.map((sf) => ({
        id: `smart-${sf.id}`,
        group: "Gespeicherte Ansichten",
        label: sf.name,
        badge: String(sf.document_count),
        icon:
          sf.icon === "alert" ? (
            <AlertCircle size={15} style={{ color: sf.color }} />
          ) : sf.icon === "clock" ? (
            <CalendarClock size={15} style={{ color: sf.color }} />
          ) : (
            <Filter size={15} style={{ color: sf.color }} />
          ),
        run: () => onSelectView({ kind: "smart", smartFolderId: sf.id }),
      })),
    ];

    for (const v of views) {
      if (matches(`${v.label} ${v.subtitle ?? ""}`)) {
        list.push(v);
      }
    }

    // 4. Folders
    for (const folder of flatFolders) {
      if (matches(`${folder.name} ${folder.relativePath} ${folder.description}`)) {
        list.push({
          id: `folder-${folder.id}`,
          group: "Ordner",
          label: `/${folder.relativePath}`,
          subtitle: folder.description || undefined,
          badge: folder.document_count > 0 ? String(folder.document_count) : undefined,
          icon: <FolderIcon size={15} />,
          run: () => onSelectView({ kind: "folder", folderId: folder.id }),
        });
      }
    }

    // 5. Tags
    for (const tag of tags) {
      if (matches(tag.name)) {
        list.push({
          id: `tag-${tag.id}`,
          group: "Tags",
          label: `# ${tag.name}`,
          badge: String(tag.document_count),
          icon: <TagIcon size={14} style={{ color: tag.color }} />,
          run: () => onSelectView({ kind: "tag", tagId: tag.id }),
        });
      }
    }

    return list;
  }, [
    query,
    docHits,
    flatFolders,
    smartFolders,
    tags,
    vaultInfo,
    aiStatus,
    theme,
    onOpenDocument,
    onImportViaDialog,
    onImportPhotosAsPdf,
    onImportFromClipboard,
    onImportFromAppleMail,
    onToggleSorter,
    onLockVault,
    onUnlockSecrets,
    onCreateFolder,
    onClassifyInbox,
    onOpenSmartRules,
    onRunSmartRules,
    onRebuildSemanticIndex,
    onCheckDeadlines,
    onToggleOllama,
    onSyncVault,
    onOpenSettings,
    onToggleTheme,
    onSelectView,
  ]);

  useEffect(() => {
    setActiveIndex((idx) => (items.length === 0 ? 0 : Math.min(idx, items.length - 1)));
  }, [items.length]);

  if (!open) return null;

  const executeItem = (item: PaletteItem | undefined) => {
    if (!item) return;
    onClose();
    item.run();
  };

  // Group items preserving order
  const grouped: Array<{ group: string; entries: Array<{ item: PaletteItem; index: number }> }> = [];
  items.forEach((item, index) => {
    const existing = grouped.find((g) => g.group === item.group);
    if (existing) {
      existing.entries.push({ item, index });
    } else {
      grouped.push({ group: item.group, entries: [{ item, index }] });
    }
  });

  return (
    <div
      className="cmd-palette-backdrop"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label="Befehlspalette"
    >
      <div className="cmd-palette-card" onClick={(e) => e.stopPropagation()}>
        <div className="cmd-palette-input-row">
          <Search size={16} className="muted-icon" />
          <input
            ref={inputRef}
            type="text"
            className="cmd-palette-input"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActiveIndex(0);
            }}
            placeholder="Dokumente (auch ASN-0001), Ordner, Ansichten oder Aktionen suchen…"
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setActiveIndex((i) => (items.length === 0 ? 0 : (i + 1) % items.length));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActiveIndex((i) =>
                  items.length === 0 ? 0 : (i - 1 + items.length) % items.length,
                );
              } else if (e.key === "Enter") {
                e.preventDefault();
                executeItem(items[activeIndex]);
              } else if (e.key === "Escape") {
                e.preventDefault();
                onClose();
              }
            }}
          />
          {searchingDocs && <RefreshCw size={14} className="muted-icon spin" />}
          {query && (
            <button
              type="button"
              className="icon-btn-xs"
              onClick={() => setQuery("")}
              title="Eingabe leeren"
            >
              <X size={14} />
            </button>
          )}
          <kbd className="kbd-pill">Esc</kbd>
        </div>

        <div className="cmd-palette-results">
          {items.length === 0 ? (
            <div className="cmd-palette-empty">
              Keine passenden Dokumente, Ordner oder Aktionen für „{query}“ gefunden.
            </div>
          ) : (
            grouped.map(({ group, entries }) => (
              <div key={group} className="cmd-palette-group">
                <div className="cmd-palette-group-title">{group}</div>
                {entries.map(({ item, index }) => (
                  <button
                    key={item.id}
                    type="button"
                    className={`cmd-palette-item ${index === activeIndex ? "active" : ""}`}
                    onMouseEnter={() => setActiveIndex(index)}
                    onClick={() => executeItem(item)}
                  >
                    <span className="cmd-palette-item-icon">{item.icon}</span>
                    <span className="cmd-palette-item-body">
                      <span className="cmd-palette-item-label">{item.label}</span>
                      {item.subtitle && (
                        <span className="cmd-palette-item-sub">{item.subtitle}</span>
                      )}
                    </span>
                    {item.badge && <span className="cmd-palette-badge">{item.badge}</span>}
                  </button>
                ))}
              </div>
            ))
          )}
        </div>

        <div className="cmd-palette-footer">
          <span>↑↓ Navigieren</span>
          <span>↵ Öffnen / Ausführen</span>
          <span>⌘K Ein-/Ausblenden</span>
        </div>
      </div>
    </div>
  );
};
