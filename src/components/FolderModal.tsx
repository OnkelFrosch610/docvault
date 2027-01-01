import React, { useEffect, useState } from "react";
import { X } from "lucide-react";
import type { FolderTreeNode } from "../types";

export type FolderModalMode =
  | { kind: "create"; parentId: number | null }
  | { kind: "edit"; folder: FolderTreeNode }
  | { kind: "move"; folder: FolderTreeNode };

interface FolderModalProps {
  mode: FolderModalMode;
  flatFolders: FolderTreeNode[];
  onClose: () => void;
  onCreate: (parentId: number | null, name: string, description: string) => Promise<void>;
  onUpdate: (id: number, name: string, description: string) => Promise<void>;
  onMove: (id: number, newParentId: number | null) => Promise<void>;
}

function collectDescendantIds(node: FolderTreeNode): Set<number> {
  const ids = new Set<number>([node.id]);
  const visit = (children: FolderTreeNode[]) => {
    for (const c of children) {
      ids.add(c.id);
      visit(c.children);
    }
  };
  visit(node.children);
  return ids;
}

export const FolderModal: React.FC<FolderModalProps> = ({
  mode,
  flatFolders,
  onClose,
  onCreate,
  onUpdate,
  onMove,
}) => {
  const [name, setName] = useState(mode.kind === "edit" ? mode.folder.name : "");
  const [description, setDescription] = useState(
    mode.kind === "edit" ? mode.folder.description : "",
  );
  const [parentId, setParentId] = useState<string>(() => {
    if (mode.kind === "create") {
      return mode.parentId !== null ? String(mode.parentId) : "root";
    }
    if (mode.kind === "move") {
      return mode.folder.parent_id !== null ? String(mode.folder.parent_id) : "root";
    }
    return "root";
  });
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const forbiddenMoveTargets =
    mode.kind === "move" ? collectDescendantIds(mode.folder) : new Set<number>();

  const title =
    mode.kind === "create"
      ? "Neuen Ordner anlegen"
      : mode.kind === "edit"
        ? `Ordner bearbeiten: ${mode.folder.name}`
        : `Ordner verschieben: ${mode.folder.name}`;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      if (mode.kind === "create") {
        await onCreate(
          parentId === "root" ? null : Number(parentId),
          name,
          description,
        );
      } else if (mode.kind === "edit") {
        await onUpdate(mode.folder.id, name, description);
      } else {
        await onMove(
          mode.folder.id,
          parentId === "root" ? null : Number(parentId),
        );
      }
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h3>{title}</h3>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Schließen">
            <X size={16} />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="modal-body">
          {(mode.kind === "create" || mode.kind === "move") && (
            <label className="field-label">
              <span>Übergeordneter Ordner</span>
              <select
                className="select-input"
                value={parentId}
                onChange={(e) => setParentId(e.target.value)}
              >
                <option value="root">/ (Stammebene im Tresor)</option>
                {flatFolders
                  .filter((f) => !forbiddenMoveTargets.has(f.id))
                  .map((f) => (
                    <option key={f.id} value={f.id}>
                      /{f.relativePath}
                    </option>
                  ))}
              </select>
            </label>
          )}

          {mode.kind !== "move" && (
            <>
              <label className="field-label">
                <span>Ordnername</span>
                <input
                  type="text"
                  className="text-input"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="z. B. Rechnungen, Steuern, Verträge"
                  autoFocus
                  required
                />
              </label>

              <label className="field-label">
                <span>Beschreibung / Stichwörter für lokale KI (optional)</span>
                <textarea
                  className="textarea-input"
                  rows={3}
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  placeholder="z. B. Stromrechnung, Stadtwerke, Internet, Quittungen, Abschlag"
                />
                <span className="field-hint">
                  Wird sowohl an lokales Ollama als auch an den Offline-Regel-Fallback übergeben.
                </span>
              </label>
            </>
          )}

          {error && <div className="form-error">{error}</div>}

          <div className="modal-footer">
            <button type="button" className="btn btn-ghost" onClick={onClose}>
              Abbrechen
            </button>
            <button type="submit" className="btn btn-primary" disabled={submitting}>
              {submitting
                ? "Speichere..."
                : mode.kind === "create"
                  ? "Ordner anlegen"
                  : mode.kind === "edit"
                    ? "Speichern"
                    : "Verschieben"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
