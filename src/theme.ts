export type PaletteId =
  | "obsidian-ember"
  | "polaris-glass"
  | "pear-violet"
  | "studio-editorial"
  | "botanical-lime"
  | "nordic-cobalt";

export type StyleId = "bento" | "soft" | "glass" | "editorial";

export type AccentId =
  | "default"
  | "ember"
  | "cobalt"
  | "violet"
  | "emerald"
  | "crimson";

export type DensityId = "airy" | "balanced";

export interface DesignConfig {
  palette: PaletteId;
  style: StyleId;
  accent: AccentId;
  density: DensityId;
}

export interface PaletteMeta {
  id: PaletteId;
  name: string;
  mode: "dark" | "light";
  tagline: string;
  /** [appBg, surfaceBg, sidebarBg, accentColor, textColor] */
  preview: [string, string, string, string, string];
}

export interface StyleMeta {
  id: StyleId;
  name: string;
  tagline: string;
}

export interface AccentMeta {
  id: AccentId;
  name: string;
  swatch: string;
}

export const PALETTES: PaletteMeta[] = [
  {
    id: "obsidian-ember",
    name: "Obsidian Ember",
    mode: "dark",
    tagline: "Tiefes Mattschwarz & warmes Signal-Orange",
    preview: ["#0b0c0f", "#14161b", "#0e1014", "#ff5c28", "#f4f4f6"],
  },
  {
    id: "polaris-glass",
    name: "Polaris Night",
    mode: "dark",
    tagline: "Atmosphärisches Nachtblau & Gletscher-Schimmer",
    preview: ["#0b1220", "#131e33", "#0e172a", "#38bdf8", "#eef4ff"],
  },
  {
    id: "pear-violet",
    name: "Pear Violet",
    mode: "dark",
    tagline: "Royal Indigo & leuchtendes Violett",
    preview: ["#100c20", "#191333", "#130e27", "#a855f7", "#f4f0ff"],
  },
  {
    id: "studio-editorial",
    name: "Studio Editorial",
    mode: "light",
    tagline: "Warmes Galerie-Papier, reines Weiß & Tinte",
    preview: ["#f4f2ec", "#ffffff", "#ece9e1", "#141518", "#141518"],
  },
  {
    id: "botanical-lime",
    name: "Botanical Sage",
    mode: "light",
    tagline: "Frisches Salbei-Weiß & lebendiges Waldgrün",
    preview: ["#f3f6ef", "#ffffff", "#eaf1e4", "#15803d", "#132217"],
  },
  {
    id: "nordic-cobalt",
    name: "Nordic Cobalt",
    mode: "light",
    tagline: "Klares Eisweiß & elektrisches Kobaltblau",
    preview: ["#f3f6fc", "#ffffff", "#eaeff9", "#1d4ed8", "#0f172a"],
  },
];

export const STYLES: StyleMeta[] = [
  {
    id: "bento",
    name: "Bento Airy",
    tagline: "Schwebende, voneinander abgesetzte Paneele mit viel Luft",
  },
  {
    id: "glass",
    name: "Frosted Glass",
    tagline: "Transluzentes Milchglas mit sanftem Umgebungs-Schimmer",
  },
  {
    id: "editorial",
    name: "Editorial Sharp",
    tagline: "Architektonische klare Kanten, Magazin-Typografie & null Schatten",
  },
  {
    id: "soft",
    name: "Modern Soft",
    tagline: "Zeitlose, harmonisch abgerundete Desktop-Flächen",
  },
];

export const ACCENTS: AccentMeta[] = [
  { id: "default", name: "Theme-Standard", swatch: "linear-gradient(135deg,#ff5c28,#3b82f6,#8b5cf6)" },
  { id: "ember", name: "Signal-Orange", swatch: "#ff5c28" },
  { id: "cobalt", name: "Kobaltblau", swatch: "#2563eb" },
  { id: "violet", name: "Royal-Violett", swatch: "#8b5cf6" },
  { id: "emerald", name: "Smaragd", swatch: "#10b981" },
  { id: "crimson", name: "Rubinrot", swatch: "#e11d48" },
];

const STORAGE_KEY = "docvault-design-v2";

export const DEFAULT_DESIGN: DesignConfig = {
  palette: "obsidian-ember",
  style: "bento",
  accent: "default",
  density: "airy",
};

export function getPaletteMeta(id: PaletteId): PaletteMeta {
  return PALETTES.find((p) => p.id === id) ?? PALETTES[0];
}

export function getStyleMeta(id: StyleId): StyleMeta {
  return STYLES.find((s) => s.id === id) ?? STYLES[0];
}

export function loadDesignConfig(): DesignConfig {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<DesignConfig>;
      const palette = PALETTES.some((p) => p.id === parsed.palette)
        ? (parsed.palette as PaletteId)
        : DEFAULT_DESIGN.palette;
      const style = STYLES.some((s) => s.id === parsed.style)
        ? (parsed.style as StyleId)
        : DEFAULT_DESIGN.style;
      const accent = ACCENTS.some((a) => a.id === parsed.accent)
        ? (parsed.accent as AccentId)
        : DEFAULT_DESIGN.accent;
      const density =
        parsed.density === "airy" || parsed.density === "balanced"
          ? parsed.density
          : DEFAULT_DESIGN.density;
      return { palette, style, accent, density };
    }
    // Migrate legacy light/dark preference gracefully
    const legacy = localStorage.getItem("docvault-theme");
    if (legacy === "light") {
      return { ...DEFAULT_DESIGN, palette: "studio-editorial" };
    }
    if (legacy === "dark") {
      return { ...DEFAULT_DESIGN, palette: "obsidian-ember" };
    }
    const prefersDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches;
    return {
      ...DEFAULT_DESIGN,
      palette: prefersDark ? "obsidian-ember" : "studio-editorial",
    };
  } catch {
    return DEFAULT_DESIGN;
  }
}

export function saveDesignConfig(config: DesignConfig): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(config));
    const meta = getPaletteMeta(config.palette);
    localStorage.setItem("docvault-theme", meta.mode);
  } catch {
    // ignore storage errors
  }
}

export function applyDesignConfig(config: DesignConfig): void {
  const meta = getPaletteMeta(config.palette);
  const root = document.documentElement;
  root.setAttribute("data-theme", meta.mode);
  root.setAttribute("data-palette", config.palette);
  root.setAttribute("data-style", config.style);
  root.setAttribute("data-accent", config.accent);
  root.setAttribute("data-density", config.density);
}
