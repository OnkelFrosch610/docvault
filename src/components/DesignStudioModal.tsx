import React, { useEffect } from "react";
import {
  Check,
  LayoutGrid,
  Moon,
  Palette,
  RotateCcw,
  Sliders,
  Sparkles,
  Sun,
  X,
} from "lucide-react";
import {
  ACCENTS,
  DEFAULT_DESIGN,
  PALETTES,
  STYLES,
  type DesignConfig,
} from "../theme";

interface DesignStudioModalProps {
  design: DesignConfig;
  onChange: (next: DesignConfig) => void;
  onClose: () => void;
}

export const DesignStudioModal: React.FC<DesignStudioModalProps> = ({
  design,
  onChange,
  onClose,
}) => {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const darkPalettes = PALETTES.filter((p) => p.mode === "dark");
  const lightPalettes = PALETTES.filter((p) => p.mode === "light");

  return (
    <div className="design-drawer-backdrop" onClick={onClose}>
      <aside
        className="design-drawer"
        onClick={(e) => e.stopPropagation()}
        aria-label="Design & Styling Studio"
      >
        <div className="design-drawer-header">
          <div className="design-drawer-title">
            <span className="design-drawer-badge">
              <Palette size={15} />
            </span>
            <div>
              <h3>Design & Styling</h3>
              <p>Jeder Klick verändert die App sofort live</p>
            </div>
          </div>
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Design-Studio schließen"
          >
            <X size={16} />
          </button>
        </div>

        <div className="design-drawer-body">
          {/* 1. Structural Stylings */}
          <section className="design-section">
            <div className="design-section-head">
              <LayoutGrid size={13} />
              <span>Struktur & Styling-Variante</span>
            </div>
            <div className="style-cards-grid">
              {STYLES.map((st) => {
                const active = design.style === st.id;
                return (
                  <button
                    key={st.id}
                    type="button"
                    className={`style-choice-card ${active ? "active" : ""}`}
                    onClick={() => onChange({ ...design, style: st.id })}
                  >
                    <div className={`style-wireframe wf-${st.id}`}>
                      <span className="wf-sidebar" />
                      <span className="wf-main">
                        <span className="wf-row" />
                        <span className="wf-row short" />
                      </span>
                    </div>
                    <div className="style-choice-copy">
                      <div className="style-choice-top">
                        <strong>{st.name}</strong>
                        {active && <Check size={13} className="design-check" />}
                      </div>
                      <span>{st.tagline}</span>
                    </div>
                  </button>
                );
              })}
            </div>
          </section>

          {/* 2. Dark Color Worlds */}
          <section className="design-section">
            <div className="design-section-head">
              <Moon size={13} />
              <span>Dunkle Farb-Welten</span>
            </div>
            <div className="palette-cards-grid">
              {darkPalettes.map((p) => {
                const active = design.palette === p.id;
                const [appBg, surfBg, sideBg, acc, txt] = p.preview;
                return (
                  <button
                    key={p.id}
                    type="button"
                    className={`palette-choice-card ${active ? "active" : ""}`}
                    onClick={() => onChange({ ...design, palette: p.id })}
                  >
                    <div
                      className="palette-mini-ui"
                      style={{ background: appBg }}
                    >
                      <span
                        className="pm-side"
                        style={{ background: sideBg }}
                      >
                        <i style={{ background: acc }} />
                        <i style={{ background: txt, opacity: 0.25 }} />
                        <i style={{ background: txt, opacity: 0.18 }} />
                      </span>
                      <span
                        className="pm-main"
                        style={{ background: surfBg }}
                      >
                        <span
                          className="pm-pill"
                          style={{ background: acc }}
                        />
                        <span
                          className="pm-line"
                          style={{ background: txt, opacity: 0.65 }}
                        />
                        <span
                          className="pm-line sm"
                          style={{ background: txt, opacity: 0.25 }}
                        />
                      </span>
                    </div>
                    <div className="palette-choice-meta">
                      <div className="style-choice-top">
                        <strong>{p.name}</strong>
                        {active && <Check size={13} className="design-check" />}
                      </div>
                      <span>{p.tagline}</span>
                    </div>
                  </button>
                );
              })}
            </div>
          </section>

          {/* 3. Light Color Worlds */}
          <section className="design-section">
            <div className="design-section-head">
              <Sun size={13} />
              <span>Helle Farb-Welten</span>
            </div>
            <div className="palette-cards-grid">
              {lightPalettes.map((p) => {
                const active = design.palette === p.id;
                const [appBg, surfBg, sideBg, acc, txt] = p.preview;
                return (
                  <button
                    key={p.id}
                    type="button"
                    className={`palette-choice-card ${active ? "active" : ""}`}
                    onClick={() => onChange({ ...design, palette: p.id })}
                  >
                    <div
                      className="palette-mini-ui"
                      style={{ background: appBg }}
                    >
                      <span
                        className="pm-side"
                        style={{ background: sideBg }}
                      >
                        <i style={{ background: acc }} />
                        <i style={{ background: txt, opacity: 0.28 }} />
                        <i style={{ background: txt, opacity: 0.18 }} />
                      </span>
                      <span
                        className="pm-main"
                        style={{ background: surfBg }}
                      >
                        <span
                          className="pm-pill"
                          style={{ background: acc }}
                        />
                        <span
                          className="pm-line"
                          style={{ background: txt, opacity: 0.65 }}
                        />
                        <span
                          className="pm-line sm"
                          style={{ background: txt, opacity: 0.22 }}
                        />
                      </span>
                    </div>
                    <div className="palette-choice-meta">
                      <div className="style-choice-top">
                        <strong>{p.name}</strong>
                        {active && <Check size={13} className="design-check" />}
                      </div>
                      <span>{p.tagline}</span>
                    </div>
                  </button>
                );
              })}
            </div>
          </section>

          {/* 4. Accent Color Override */}
          <section className="design-section">
            <div className="design-section-head">
              <Sparkles size={13} />
              <span>Akzentfarbe</span>
            </div>
            <div className="accent-swatches-row">
              {ACCENTS.map((ac) => {
                const active = design.accent === ac.id;
                return (
                  <button
                    key={ac.id}
                    type="button"
                    className={`accent-swatch-btn ${active ? "active" : ""}`}
                    onClick={() => onChange({ ...design, accent: ac.id })}
                    title={ac.name}
                  >
                    <span
                      className="accent-swatch-dot"
                      style={{ background: ac.swatch }}
                    >
                      {active && <Check size={11} color="#fff" strokeWidth={3} />}
                    </span>
                    <span>{ac.name}</span>
                  </button>
                );
              })}
            </div>
          </section>

          {/* 5. Spacing / Density */}
          <section className="design-section">
            <div className="design-section-head">
              <Sliders size={13} />
              <span>Abstände & Luftigkeit</span>
            </div>
            <div className="density-segment">
              <button
                type="button"
                className={`density-btn ${design.density === "airy" ? "active" : ""}`}
                onClick={() => onChange({ ...design, density: "airy" })}
              >
                <strong>Luftig (Empfohlen)</strong>
                <span>Viel Raum, entspanntes Lesen</span>
              </button>
              <button
                type="button"
                className={`density-btn ${design.density === "balanced" ? "active" : ""}`}
                onClick={() => onChange({ ...design, density: "balanced" })}
              >
                <strong>Kompakt</strong>
                <span>Mehr Zeilen im Überblick</span>
              </button>
            </div>
          </section>
        </div>

        <div className="design-drawer-footer">
          <button
            type="button"
            className="btn btn-ghost btn-xs"
            onClick={() => onChange(DEFAULT_DESIGN)}
          >
            <RotateCcw size={13} />
            <span>Standard wiederherstellen</span>
          </button>
          <button
            type="button"
            className="btn btn-primary btn-xs"
            onClick={onClose}
          >
            Fertig
          </button>
        </div>
      </aside>
    </div>
  );
};
