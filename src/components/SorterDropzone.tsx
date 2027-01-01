import React, { useCallback, useEffect, useMemo, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  CheckCircle2,
  ClipboardPaste,
  ExternalLink,
  FolderLock,
  Mail,
  Upload,
} from "lucide-react";
import { api, buildFolderTree, flattenFolderTree, IS_MAC, SORTER_SHORTCUT } from "../api";
import type { Folder } from "../types";

const IMAGE_EXTS = new Set(["jpg", "jpeg", "png", "heic", "webp", "tiff", "tif"]);

export const SorterDropzone: React.FC = () => {
  const [folders, setFolders] = useState<Folder[]>([]);
  const [targetFolder, setTargetFolder] = useState<string>("inbox");
  const [dragActive, setDragActive] = useState(false);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string>(
    "Dateien, .eml-Mails oder Screenshots hier ablegen",
  );
  const [statusKind, setStatusKind] = useState<"idle" | "ok" | "err">("idle");

  useEffect(() => {
    const saved = localStorage.getItem("docvault-theme");
    const theme =
      saved === "light" || saved === "dark"
        ? saved
        : window.matchMedia?.("(prefers-color-scheme: dark)").matches
          ? "dark"
          : "light";
    document.documentElement.setAttribute("data-theme", theme);
    api.listFolders().then(setFolders).catch(() => {});
  }, []);

  const flatFolders = useMemo(
    () => flattenFolderTree(buildFolderTree(folders)),
    [folders],
  );

  const resolvedTargetId = targetFolder === "inbox" ? null : Number(targetFolder);

  const importDroppedPaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      setBusy(true);
      setStatusKind("idle");
      try {
        const photoPaths: string[] = [];
        const docPaths: string[] = [];
        for (const p of paths) {
          const ext = p.split(".").pop()?.toLowerCase() ?? "";
          if (IMAGE_EXTS.has(ext)) photoPaths.push(p);
          else docPaths.push(p);
        }

        let importedTotal = 0;
        let lastName = "";

        if (docPaths.length > 0) {
          const r = await api.importFiles(docPaths, resolvedTargetId);
          importedTotal += r.imported.length;
          if (r.imported[0]) lastName = r.imported[0].file_name;
        }
        if (photoPaths.length > 0) {
          const r = await api.importPhotoAsPdf(photoPaths, resolvedTargetId);
          importedTotal += r.imported.length;
          if (r.imported[0]) lastName = r.imported[0].file_name;
        }

        if (importedTotal > 0) {
          await api.notifyVaultChanged(importedTotal);
          setStatusKind("ok");
          setStatus(
            importedTotal === 1
              ? `✓ '${lastName}' importiert`
              : `✓ ${importedTotal} Dateien importiert`,
          );
        } else {
          setStatusKind("err");
          setStatus("Bereits vorhanden (Duplikat) oder nicht unterstützt.");
        }
      } catch (err) {
        setStatusKind("err");
        setStatus(String(err));
      } finally {
        setBusy(false);
      }
    },
    [resolvedTargetId],
  );

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    try {
      getCurrentWebview()
        .onDragDropEvent((event) => {
          if (event.payload.type === "enter" || event.payload.type === "over") {
            setDragActive(true);
          } else if (event.payload.type === "leave") {
            setDragActive(false);
          } else if (event.payload.type === "drop") {
            setDragActive(false);
            importDroppedPaths(event.payload.paths);
          }
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {});
    } catch {
      // outside tauri runtime
    }
    return () => {
      if (unlisten) unlisten();
    };
  }, [importDroppedPaths]);

  const handleClipboard = async () => {
    setBusy(true);
    try {
      const r = await api.importFromClipboard(resolvedTargetId);
      if (r.imported.length > 0) {
        await api.notifyVaultChanged(r.imported.length);
        setStatusKind("ok");
        setStatus(`✓ Aus Zwischenablage: '${r.imported[0].file_name}'`);
      } else {
        setStatusKind("err");
        setStatus("Duplikat aus Zwischenablage übersprungen.");
      }
    } catch (err) {
      setStatusKind("err");
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleAppleMail = async () => {
    setBusy(true);
    try {
      const r = await api.importFromAppleMail(null, resolvedTargetId);
      if (r.imported.length > 0) {
        await api.notifyVaultChanged(r.imported.length);
        setStatusKind("ok");
        setStatus(`✓ ${r.imported.length} Mail(s) aus Apple Mail importiert`);
      } else {
        setStatusKind("err");
        setStatus("Keine neuen Mails gefunden.");
      }
    } catch (err) {
      setStatusKind("err");
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="sorter-shell">
      <div className="sorter-header">
        <div className="sorter-brand">
          <FolderLock size={15} />
          <strong>DocVault Sorter</strong>
          <kbd className="kbd-pill">{SORTER_SHORTCUT}</kbd>
        </div>
        <button
          type="button"
          className="btn btn-ghost btn-xs"
          onClick={() => api.showMainWindow()}
          title="DocVault Hauptfenster öffnen"
        >
          <ExternalLink size={12} />
          <span>Öffnen</span>
        </button>
      </div>

      <label className="sorter-target-row">
        <span>Ziel:</span>
        <select
          className="select-input select-compact"
          value={targetFolder}
          onChange={(e) => setTargetFolder(e.target.value)}
        >
          <option value="inbox">Posteingang (_inbox · Smart Rules aktiv)</option>
          {flatFolders.map((f) => (
            <option key={f.id} value={f.id}>
              /{f.relativePath} {f.is_secret ? "🔒" : ""}
            </option>
          ))}
        </select>
      </label>

      <div
        className={`sorter-drop-target ${dragActive ? "active" : ""}`}
        onClick={async () => {
          const picked = await api.pickFilesToImport();
          if (picked.length > 0) await importDroppedPaths(picked);
        }}
        role="button"
        tabIndex={0}
      >
        {statusKind === "ok" ? (
          <CheckCircle2 size={26} className="sorter-ok-icon" />
        ) : (
          <Upload size={26} className="muted-icon" />
        )}
        <strong>
          {busy
            ? "Importiere lokal…"
            : dragActive
              ? "Loslassen zum Einwerfen!"
              : "Hierher ziehen oder klicken"}
        </strong>
        <span className={`sorter-status ${statusKind}`}>{status}</span>
      </div>

      <div className="sorter-quick-row">
        <button
          type="button"
          className="btn btn-secondary btn-xs"
          disabled={busy}
          onClick={handleClipboard}
          title="Screenshot oder Text aus der Zwischenablage direkt in DocVault speichern"
        >
          <ClipboardPaste size={13} />
          <span>Zwischenablage</span>
        </button>
        {IS_MAC ? (
          <button
            type="button"
            className="btn btn-secondary btn-xs"
            disabled={busy}
            onClick={handleAppleMail}
            title="Aktuell markierte E-Mail(s) aus Apple Mail inkl. PDF-Anhängen importieren"
          >
            <Mail size={13} />
            <span>Apple Mail</span>
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-secondary btn-xs"
            disabled={busy}
            onClick={async () => {
              const picked = await api.pickFilesToImport();
              if (picked.length > 0) await importDroppedPaths(picked);
            }}
            title="Dateien oder .eml-E-Mails zum Import auswählen"
          >
            <Upload size={13} />
            <span>Datei wählen</span>
          </button>
        )}
      </div>
    </div>
  );
};
