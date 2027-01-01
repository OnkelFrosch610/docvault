import React, { useRef, useState } from "react";
import {
  Bot,
  Database,
  FileText,
  Folder as FolderIcon,
  RefreshCw,
  Send,
  Sparkles,
  Tag as TagIcon,
  Trash2,
  User,
} from "lucide-react";
import { api, formatAsn, formatEuro } from "../api";
import type {
  ArchiveChatTurn,
  ChatSourceDoc,
  FolderTreeNode,
  Tag,
  VaultInfo,
} from "../types";

interface ArchiveChatViewProps {
  flatFolders: FolderTreeNode[];
  tags: Tag[];
  vaultInfo: VaultInfo | null;
  onOpenDocument: (documentId: number, fileName: string) => void;
  onRebuildIndex: () => Promise<void>;
}

interface ChatEntry {
  id: number;
  role: "user" | "assistant";
  content: string;
  sources?: ChatSourceDoc[];
  model?: string;
  sourceMode?: string;
  computedSum?: number | null;
  totalScanned?: number;
}

const STARTER_PROMPTS = [
  "Wie viel habe ich dieses Jahr insgesamt für Rechnungen ausgegeben?",
  "Welche Rechnungen sind aktuell noch unbezahlt?",
  "Welche Verträge laufen bald aus oder müssen gekündigt werden?",
  "Welche Dokumente erfordern aktuell meine Aufmerksamkeit?",
];

export const ArchiveChatView: React.FC<ArchiveChatViewProps> = ({
  flatFolders,
  tags,
  vaultInfo,
  onOpenDocument,
  onRebuildIndex,
}) => {
  const [messages, setMessages] = useState<ChatEntry[]>([]);
  const [input, setInput] = useState("");
  const [folderScope, setFolderScope] = useState<string>("");
  const [tagScope, setTagScope] = useState<string>("");
  const [yearScope, setYearScope] = useState<string>("");
  const [sending, setSending] = useState(false);
  const [reindexing, setReindexing] = useState(false);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const sendQuestion = async (rawQuestion: string) => {
    const q = rawQuestion.trim();
    if (!q || sending) return;

    const userMsg: ChatEntry = {
      id: Date.now(),
      role: "user",
      content: q,
    };
    const nextHistory: ArchiveChatTurn[] = messages.slice(-6).map((m) => ({
      role: m.role,
      content: m.content,
    }));

    setMessages((prev) => [...prev, userMsg]);
    setInput("");
    setSending(true);
    setTimeout(() => {
      scrollRef.current?.scrollTo({
        top: scrollRef.current.scrollHeight,
        behavior: "smooth",
      });
    }, 30);

    try {
      const resp = await api.chatWithArchive({
        question: q,
        history: nextHistory,
        folderId: folderScope ? Number(folderScope) : null,
        tagId: tagScope ? Number(tagScope) : null,
        year: yearScope.trim() || null,
      });

      const assistantMsg: ChatEntry = {
        id: Date.now() + 1,
        role: "assistant",
        content: resp.answer,
        sources: resp.sources,
        model: resp.model,
        sourceMode: resp.source_mode,
        computedSum: resp.computed_sum,
        totalScanned: resp.total_scanned,
      };
      setMessages((prev) => [...prev, assistantMsg]);
    } catch (err) {
      setMessages((prev) => [
        ...prev,
        {
          id: Date.now() + 1,
          role: "assistant",
          content: `Fehler bei der lokalen Archiv-Anfrage: ${String(err)}`,
          sourceMode: "error",
        },
      ]);
    } finally {
      setSending(false);
      setTimeout(() => {
        scrollRef.current?.scrollTo({
          top: scrollRef.current.scrollHeight,
          behavior: "smooth",
        });
      }, 50);
    }
  };

  const handleReindex = async () => {
    setReindexing(true);
    try {
      await onRebuildIndex();
    } finally {
      setReindexing(false);
    }
  };

  return (
    <section className="pane pane-chat-workspace">
      <div className="chat-workspace-header">
        <div className="chat-header-title-row">
          <div className="chat-title-group">
            <span className="chat-avatar-badge">
              <Sparkles size={16} />
            </span>
            <div>
              <h2>Chat mit meinen Dokumenten</h2>
              <span className="chat-subtitle">
                100 % lokales RAG (Hybrid Search: FTS5 + Embeddings + gemma3:4b) · Klickbare Quellen
              </span>
            </div>
          </div>

          <div className="chat-header-actions">
            <button
              type="button"
              className="btn btn-secondary btn-xs"
              disabled={reindexing}
              onClick={handleReindex}
              title="Semantischen Embedding-Index für alle Dokumente neu berechnen"
            >
              <Database size={13} />
              <span>
                {reindexing
                  ? "Indexiere…"
                  : `Index: ${vaultInfo?.embedded_documents_count ?? 0}/${vaultInfo?.total_documents ?? 0}`}
              </span>
              <RefreshCw size={12} className={reindexing ? "spin" : ""} />
            </button>
            {messages.length > 0 && (
              <button
                type="button"
                className="btn btn-ghost btn-xs"
                onClick={() => setMessages([])}
                title="Chatverlauf leeren"
              >
                <Trash2 size={13} />
                <span>Neu</span>
              </button>
            )}
          </div>
        </div>

        {/* Optional Scope Filters */}
        <div className="chat-scope-bar">
          <label className="chat-scope-field">
            <FolderIcon size={12} className="muted-icon" />
            <select
              className="select-input select-compact"
              value={folderScope}
              onChange={(e) => setFolderScope(e.target.value)}
            >
              <option value="">Alle Ordner</option>
              {flatFolders.map((f) => (
                <option key={f.id} value={f.id}>
                  /{f.relativePath}
                </option>
              ))}
            </select>
          </label>

          <label className="chat-scope-field">
            <TagIcon size={12} className="muted-icon" />
            <select
              className="select-input select-compact"
              value={tagScope}
              onChange={(e) => setTagScope(e.target.value)}
            >
              <option value="">Alle Tags</option>
              {tags.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
          </label>

          <label className="chat-scope-field">
            <span className="muted-copy">Jahr:</span>
            <input
              type="text"
              maxLength={4}
              className="text-input chat-year-input"
              value={yearScope}
              onChange={(e) => setYearScope(e.target.value.replace(/\D/g, ""))}
              placeholder="z. B. 2026"
            />
          </label>
        </div>
      </div>

      <div ref={scrollRef} className="chat-messages-scroll">
        {messages.length === 0 ? (
          <div className="chat-empty-state">
            <Bot size={36} className="muted-icon" />
            <h3>Stelle eine Frage an dein gesamtes Dokumentenarchiv</h3>
            <p>
              DocVault durchsucht deine Dokumente semantisch und per Volltext, summiert erkannte
              Beträge automatisch und liefert dir Antworten mit direkt klickbaren Originalbelegen.
            </p>
            <div className="chat-starter-grid">
              {STARTER_PROMPTS.map((prompt) => (
                <button
                  key={prompt}
                  type="button"
                  className="chat-starter-chip"
                  onClick={() => sendQuestion(prompt)}
                >
                  <Sparkles size={13} />
                  <span>{prompt}</span>
                </button>
              ))}
            </div>
          </div>
        ) : (
          <div className="chat-thread">
            {messages.map((msg) => (
              <div key={msg.id} className={`chat-bubble-row ${msg.role}`}>
                <div className="chat-role-icon">
                  {msg.role === "user" ? <User size={15} /> : <Bot size={15} />}
                </div>
                <div className="chat-bubble-body">
                  <div className="chat-bubble-content">{msg.content}</div>

                  {msg.role === "assistant" && (
                    <div className="chat-meta-footer">
                      {msg.computedSum !== null && msg.computedSum !== undefined && (
                        <span className="chat-sum-pill">
                          Erkannte Summe: {formatEuro(msg.computedSum)}
                        </span>
                      )}
                      {msg.model && (
                        <span className="source-pill">
                          {msg.sourceMode === "ollama" ? `Lokal · ${msg.model}` : "Offline-Auswertung"}
                        </span>
                      )}
                      {msg.totalScanned !== undefined && (
                        <span className="muted-copy">
                          {msg.sources?.length ?? 0} Quellen aus {msg.totalScanned} Dokumenten
                        </span>
                      )}
                    </div>
                  )}

                  {msg.sources && msg.sources.length > 0 && (
                    <div className="chat-sources-grid">
                      {msg.sources.map((src, idx) => (
                        <button
                          key={src.document_id}
                          type="button"
                          className="chat-source-card"
                          onClick={() => onOpenDocument(src.document_id, src.file_name)}
                          title={`${src.file_name} direkt im Tab öffnen`}
                        >
                          <div className="chat-source-top">
                            <span className="chat-source-num">[{idx + 1}]</span>
                            <FileText size={12} />
                            <span className="chat-source-name">{src.file_name}</span>
                            {src.asn !== null && (
                              <span className="asn-mini-pill">{formatAsn(src.asn)}</span>
                            )}
                          </div>
                          <div className="chat-source-sub">
                            {src.sender && <span>{src.sender}</span>}
                            {src.doc_date && <span>{src.doc_date}</span>}
                            {src.invoice_amount !== null && (
                              <strong>{formatEuro(src.invoice_amount)}</strong>
                            )}
                            {src.similarity > 0 && (
                              <span className="sim-pill">
                                {Math.round(src.similarity * 100)} %
                              </span>
                            )}
                          </div>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            ))}

            {sending && (
              <div className="chat-bubble-row assistant">
                <div className="chat-role-icon">
                  <RefreshCw size={15} className="spin" />
                </div>
                <div className="chat-bubble-body">
                  <div className="chat-bubble-content muted-copy">
                    Durchsuche Archiv (Hybrid Search) und formuliere lokale Antwort mit gemma3:4b…
                  </div>
                </div>
              </div>
            )}
          </div>
        )}
      </div>

      <form
        className="chat-input-dock"
        onSubmit={(e) => {
          e.preventDefault();
          sendQuestion(input);
        }}
      >
        <input
          type="text"
          className="text-input chat-main-input"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder="Frage an dein Archiv stellen (z. B. „Wie viel habe ich 2026 für Strom gezahlt?“)"
          disabled={sending}
        />
        <button
          type="submit"
          className="btn btn-primary"
          disabled={sending || !input.trim()}
        >
          <Send size={15} />
          <span>Fragen</span>
        </button>
      </form>
    </section>
  );
};
