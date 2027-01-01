import React from "react";
import {
  AlertTriangle,
  Bell,
  BookOpen,
  CalendarClock,
  CalendarPlus,
  FileSignature,
  FileSpreadsheet,
  RefreshCw,
} from "lucide-react";
import { formatEuro } from "../api";
import type { ContractOverview } from "../types";

interface ContractsViewProps {
  overview: ContractOverview | null;
  loading: boolean;
  onRefresh: () => void;
  onCheckNotifications: () => void;
  onOpenDocument: (documentId: number, fileName: string) => void;
  onSelectDocument: (documentId: number) => void;
  onExportDeadlineIcs: (documentId: number) => void;
  onExportTaxBundle: (documentIds: number[], defaultName: string) => void;
}

function computeDaysUntil(isoDate: string | null): number | null {
  if (!isoDate) return null;
  const target = new Date(`${isoDate}T00:00:00`);
  if (Number.isNaN(target.getTime())) return null;
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  return Math.round((target.getTime() - today.getTime()) / (1000 * 60 * 60 * 24));
}

export const ContractsView: React.FC<ContractsViewProps> = ({
  overview,
  loading,
  onRefresh,
  onCheckNotifications,
  onOpenDocument,
  onSelectDocument,
  onExportDeadlineIcs,
  onExportTaxBundle,
}) => {
  const contracts = overview?.contracts ?? [];

  return (
    <section className="pane pane-contracts-workspace">
      <div className="contracts-header">
        <div className="contracts-title-row">
          <div>
            <h2>Verträge & Kündigungsfristen</h2>
            <span className="chat-subtitle">
              Automatische Erkennung von Laufzeit, Kündigungsfrist, Verlängerung & monatlichen Fixkosten
            </span>
          </div>
          <div className="contracts-header-actions">
            <button
              type="button"
              className="btn btn-secondary btn-xs"
              onClick={onCheckNotifications}
              title="Anstehende Kündigungs- und Zahlungsfristen prüfen & macOS-Benachrichtigung senden"
            >
              <Bell size={13} />
              <span>Fristen-Benachrichtigung</span>
            </button>
            {contracts.length > 0 && (
              <button
                type="button"
                className="btn btn-secondary btn-xs"
                onClick={() =>
                  onExportTaxBundle(
                    contracts.map((c) => c.id),
                    `DocVault_Vertraege_${new Date().toISOString().slice(0, 10)}.zip`,
                  )
                }
              >
                <FileSpreadsheet size={13} />
                <span>Export (ZIP+CSV)</span>
              </button>
            )}
            <button
              type="button"
              className="icon-btn"
              onClick={onRefresh}
              title="Aktualisieren"
            >
              <RefreshCw size={14} className={loading ? "spin" : ""} />
            </button>
          </div>
        </div>

        {/* KPI Strip */}
        <div className="contracts-kpi-grid">
          <div className="kpi-card">
            <span className="kpi-label">Erfasste Verträge</span>
            <strong className="kpi-value">{contracts.length}</strong>
          </div>
          <div className="kpi-card">
            <span className="kpi-label">Monatliche Fixkosten</span>
            <strong className="kpi-value">
              {formatEuro(overview?.total_monthly_cost ?? 0)}
            </strong>
          </div>
          <div className="kpi-card">
            <span className="kpi-label">Jährliche Fixkosten</span>
            <strong className="kpi-value">
              {formatEuro(overview?.total_yearly_cost ?? 0)}
            </strong>
          </div>
          <div
            className={`kpi-card ${
              (overview?.urgent_count ?? 0) > 0 ? "kpi-urgent" : ""
            }`}
          >
            <span className="kpi-label">Kündigungsfrist ≤ 60 Tage</span>
            <strong className="kpi-value">{overview?.urgent_count ?? 0}</strong>
          </div>
        </div>
      </div>

      <div className="contracts-list-scroll">
        {loading && contracts.length === 0 ? (
          <div className="empty-list">Lade Verträge…</div>
        ) : contracts.length === 0 ? (
          <div className="empty-list">
            <FileSignature size={34} className="muted-icon" />
            <h3>Noch keine Verträge erfasst</h3>
            <p>
              Importiere einen Vertrag (z. B. Mobilfunk, Strom, Versicherung, Fitnessstudio) oder
              markiere ein beliebiges Dokument rechts im Inspektor unter „Vertrag & Kündigungsfrist“.
            </p>
          </div>
        ) : (
          <div className="contracts-cards-grid">
            {contracts.map((doc) => {
              const daysLeft = computeDaysUntil(doc.cancel_by_date);
              const urgencyClass =
                daysLeft === null
                  ? "neutral"
                  : daysLeft < 0
                    ? "overdue"
                    : daysLeft <= 30
                      ? "urgent"
                      : daysLeft <= 60
                        ? "soon"
                        : "safe";

              return (
                <div
                  key={doc.id}
                  className={`contract-card contract-${urgencyClass}`}
                  onClick={() => onSelectDocument(doc.id)}
                >
                  <div className="contract-card-top">
                    <div className="contract-card-title-wrap">
                      <strong>{doc.sender || doc.file_name}</strong>
                      <span className="contract-card-file" title={doc.file_name}>
                        {doc.file_name}
                      </span>
                    </div>
                    {doc.contract_monthly_cost !== null && (
                      <span className="contract-cost-pill">
                        {formatEuro(doc.contract_monthly_cost)} / Mon.
                      </span>
                    )}
                  </div>

                  <div className="contract-meta-grid">
                    <div>
                      <span>Vertragsende</span>
                      <strong>{doc.contract_end || "Unbefristet / offen"}</strong>
                    </div>
                    <div>
                      <span>Kündigungsfrist</span>
                      <strong>
                        {doc.notice_period_days !== null
                          ? `${doc.notice_period_days} Tage`
                          : "—"}
                      </strong>
                    </div>
                    <div>
                      <span>Verlängerung</span>
                      <strong>
                        {doc.auto_renewal_months !== null
                          ? `+${doc.auto_renewal_months} Mon.`
                          : "—"}
                      </strong>
                    </div>
                  </div>

                  <div className="contract-card-footer">
                    {doc.cancel_by_date ? (
                      <span className={`cancel-countdown-pill ${urgencyClass}`}>
                        {urgencyClass === "overdue" || urgencyClass === "urgent" ? (
                          <AlertTriangle size={12} />
                        ) : (
                          <CalendarClock size={12} />
                        )}
                        <span>
                          Spätestens kündigen: {doc.cancel_by_date}
                          {daysLeft !== null
                            ? daysLeft < 0
                              ? ` (vor ${-daysLeft} Tagen)`
                              : daysLeft === 0
                                ? " (Heute!)"
                                : ` (in ${daysLeft} Tagen)`
                            : ""}
                        </span>
                      </span>
                    ) : (
                      <span className="muted-copy">Noch kein Kündigungsdatum berechnet</span>
                    )}

                    <div
                      className="contract-card-btns"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {(doc.due_date || doc.cancel_by_date) && (
                        <button
                          type="button"
                          className="btn btn-secondary btn-xs"
                          onClick={() => onExportDeadlineIcs(doc.id)}
                          title="Kündigungsfrist als .ics in Apple Kalender öffnen"
                        >
                          <CalendarPlus size={12} />
                          <span>.ics</span>
                        </button>
                      )}
                      <button
                        type="button"
                        className="btn btn-primary btn-xs"
                        onClick={() => onOpenDocument(doc.id, doc.file_name)}
                      >
                        <BookOpen size={12} />
                        <span>Öffnen</span>
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
};
