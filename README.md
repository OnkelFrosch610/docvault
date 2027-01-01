# DocVault — Rein lokale Dokumentenverwaltung (Windows, Linux & macOS)

Schlanke, 100 % lokale Desktop-App für intelligente, ordnerbasierte Dokumentenverwaltung (wie ein modernes Paperless-ngx direkt auf echten Ordnern — ohne Cloud, ohne Telemetrie, ohne externe APIs).

## Download (Fertige App für Windows, Linux & macOS)

Die fertigen Installationspakete stehen direkt unter [**GitHub Releases**](https://github.com/OnkelFrosch610/docvault/releases/latest) bereit:

| Betriebssystem | Datei | Hinweise |
| :--- | :--- | :--- |
| **Windows (64-Bit)** | `DocVault_*_x64-setup.exe` oder `.msi` | Bei Windows SmartScreen ggf. *Weitere Informationen → Trotzdem ausführen* klicken. |
| **Linux (64-Bit)** | `.AppImage`, `.deb` (Ubuntu/Debian) oder `.rpm` (Fedora) | `.AppImage` per `chmod +x` ausführbar machen oder `.deb`/`.rpm` installieren. |
| **macOS (Apple Silicon)** | `DocVault_*_aarch64.dmg` | Beim ersten Start ggf. Rechtsklick → *Öffnen* (oder `xattr -cr /Applications/DocVault.app`). |
| **macOS (Intel)** | `DocVault_*_x64.dmg` | Kompatibel ab macOS 11 Big Sur. |

> **Plattform-Hinweise (Windows & Linux):**
> - **Alles Kernfunktionen laufen 100 % nativ auf allen 3 Systemen:** Ordnerbaum, FTS5 + Hybrid-Suche, lokales Ollama, Archiv-Chat (RAG), GiroCode-QR, Steuer-CSV/ZIP, Verträge, Smart Rules, AES-256-GCM Secret-Ordner (Tresor-PIN), System-Tray-Sorter (`Alt+Shift+D`), Zwischenablage-Import, `.eml`-E-Mail-Import (Thunderbird/Outlook per Drag & Drop), Beleg-Foto-zu-PDF, PDF-Drehen/Seiten löschen/Trennen/Zusammenfügen und Split-View-Text-Diff.
> - **Optionale lokale Extras unter Windows & Linux:** Für Scan-OCR einfach lokal `tesseract` + `pdftoppm` (Poppler) installieren; für PDF-Komprimierung optional Ghostscript (`gs`/`gswin64c`). Auf macOS sind Apple Vision OCR, Apple PDFKit (inkl. PDF-Schwärzen), Touch ID & Apple Mail direkt integriert.

## Tech-Stack & Architektur

- **Desktop-Shell & Backend:** Tauri v2 + Rust (`src-tauri/`)
- **Datenbank & Volltextsuche:** SQLite (`rusqlite` bundled) im **WAL-Modus** mit **FTS5** (`documents_fts` über Dateiname, Absender und extrahierten Text, automatisch synchronisiert über SQLite-Trigger)
- **Frontend & Live Design-Studio:** React + TypeScript + Vite (`src/`), luftiges Layout mit einklappbarem linken Seitenleistenmenü, kontextuellem 3-Tab-Inspector rechts und integriertem **Design & Styling Studio** (**6 kuratierte Farb-Welten** × **4 Struktur-Stylings**: *Bento Airy*, *Frosted Glass*, *Editorial Sharp*, *Modern Soft* + Akzentfarben & Luftigkeit).
- **Dateisystem-Sicherheit:** Echte, beliebig tief verschachtelte Ordner im lokalen Tresor. `move_document` verschiebt zuerst die Datei auf der Platte und aktualisiert danach SQLite in einer Transaktion — bei Fehlern erfolgt ein automatischer Rollback auf der Platte. Duplikate werden per **SHA-256** abgefangen.
- **Unterstützte Dateitypen & OCR:** `.pdf` (inkl. **lokalem macOS Vision OCR** für gescannte PDFs ohne Textebene), `.docx`, `.odt`, `.txt`, `.md`, `.csv`, `.xlsx`. Reine Bilddateien (`.jpg`, `.png`, `.heic` usw.) werden standardmäßig ignoriert.
- **Mehrfachauswahl & Sammel-Sortierung:** Dokumente per **Auswahlrahmen (Gummiband)**, **⌘-Klick**, **⇧-Klick** oder **⌘A** markieren, gesammelt analysieren und alle Vorschläge mit einem Klick einsortieren (oder per Drag-Handle gemeinsam auf einen Ordner ziehen).
- **Integrierter Dokument-Viewer (Minimalistische Fokus-Tabs):** Doppelklick (oder „Im Tab öffnen“) öffnet Dokumente direkt in der App als schlanke Fokus-Tabs — inkl. lokal gebündeltem Retina-PDF-Rendering (`pdfjs-dist`), formatierter Blatt-Ansicht für `.docx`/`.odt`/`.md`/`.txt`, durchsuchbarer Tabellen-Ansicht für `.xlsx`/`.csv`, schwebender Zoom-/Seiten-Leiste und einklappbarer KI- & Einsortier-Spalte rechts (`⌘W` schließt den aktiven Tab).
- **Umbenennen, KI-Namensvorschläge, Drucken & Teilen (macOS-nativ):** Inline-Umbenennen direkt auf Festplatte + SQLite/FTS5 (inkl. Dateiendungs-Schutz und KI-Namensvorschlag `JJJJ-MM-TT_Absender_Thema.ext` auch beim Sammel-Einsortieren), nativer macOS-PDF-Druckdialog (`⌘P`) bzw. sauberes Druck-Layout für Office/Text, natives macOS-Teilen-Menü (`NSSharingServicePicker` für AirDrop, Mail, WhatsApp usw. – auch für mehrere ausgewählte Dateien) sowie „Im Finder zeigen“.
- **PDF-Textauswahl, `⌘F`-Suche & PDF-Werkzeuge:** Direktes Markieren/Kopieren von Text (z. B. IBAN/Rechnungsnummer) und `⌘F`-Suche im offenen PDF, seitenweises Drehen (90°), einzelne Seiten entfernen, mehrseitige PDFs direkt im Viewer an der aktuellen Seite **trennen (Split)** sowie mehrere markierte PDFs nativ über Apple `PDFKit` zusammenfügen.
- **Lernende KI, 3-Satz-Zusammenfassung & „Was muss ich tun?“-Badge:** Die lokale KI (`gemma3:4b` oder Regel-Fallback) nutzt automatisch ähnliche bereits einsortierte Dokumente als Lernbeispiele, erzeugt direkt eine 2–3-Satz-Zusammenfassung samt farbigem Handlungs-Badge (z. B. *„Überweisen bis 14.05.“*, *„Unterschreiben“*, *„Nur Ablage“* inkl. 1-Klick-„Erledigt“), erkennt Fristen (`Anstehende Fristen` inkl. **1-Klick `.ics`-Export an Apple Kalender**) und Tags (`Steuer 2026` inkl. ZIP-Export & Zeitraum-/Absender-Filter).
- **Alltag & Sicherheit (Paket 1):** **Smart Folders (*Gespeicherte Ansichten*)** in der Seitenleiste (inkl. *Handlungsbedarf*, *Unbezahlte Rechnungen*, *Fristen (30 Tage)*, *Ohne Tags* sowie eigene Filter speichern), blitzschnelle **`⌘K`-Befehlspalette**, sicherer **App-Papierkorb** (`_trash` mit **`⌘Z`-Undo**, Wiederherstellen & Endgültig löschen), **Dokument-Notizen & bidirektionale Querverweise** (z. B. *Mahnung ↔ Rechnung*) sowie fortlaufende **Archiv-Seriennummern (`ASN-0001`, …)** direkt durchsuchbar.
- **Finanzen, Verträge, Smart Rules, Hybrid Search, RAG & Vision (Paket 2):**
  - **Rechnungs-Extraktion, IBAN MOD-97, GiroCode (EPC-QR) & Steuer-Export:** Automatische Erkennung von Betrag, MwSt., IBAN (strikte ISO-13616-MOD-97-Prüfung), BIC, Rechnungsnr. & Verwendungszweck; lokaler **GiroCode-QR** zum Scannen mit der Banking-App; 1-Klick **Steuer-Paket (ZIP + Excel/DATEV-kompatible `Steuer_Summenliste.csv`)**.
  - **Hybrid Search & „Chat mit meinen Dokumenten“ (Lokales RAG):** Lokale Embeddings (`qwen3-embedding:0.6b` + Offline-Fallback) kombiniert mit FTS5 (Reciprocal Rank Fusion), automatische Erkennung semantisch ähnlicher Dokumente/Folgeversionen sowie ein eigener **Archiv-Chat** mit klickbaren Originalquellen und exakter Betrags-Summierung.
  - **Vertrags- & Kündigungsfrist-Tracker:** Automatische Berechnung des spätesten Kündigungsdatums, Fixkosten-Übersicht (Monat/Jahr), `.ics`-Export und native macOS-Erinnerungen.
  - **Deterministische Smart Rules (wie Hazel):** Wenn-Dann-Regeln mit Vorschau, die eingehende Dokumente in Millisekunden ohne KI-Wartezeit verschieben, taggen, umbenennen und mit ASN versehen.
  - **Multimodaler Vision-Scan (`gemma3:4b`) & Beleg-Foto-Scan:** Rendert PDF-Seiten lokal nativ für `gemma3:4b` Vision (ideal für Kassenbons, Tabellen & Scans) und wandelt Beleg-Fotos (`.jpg`/`.png`/`.heic`) auf Wunsch direkt in lokale PDFs um.
- **macOS-Native & Security-Highlights (Paket 3):**
  - **Touch ID Tresor-Sperre & AES-256-GCM Secret-Ordner:** App-Sperre per macOS Touch ID / Mac-Passwort (`⌘⇧L`, optional auch mit gesalzener Tresor-PIN) sowie einzelne Ordner per Schloss-Symbol echt **AES-256-GCM** auf der Festplatte verschlüsseln (im gesperrten Zustand für Liste, Suche, RAG & Viewer unsichtbar).
  - **Menüleisten-Dropzone (*Sorter*) & Globaler Shortcut (`⌥⇧D`):** Dezentes macOS-Menüleisten-Icon + schwebende Always-on-Top-Dropzone zum schnellen Einwerfen von Dateien, Beleg-Fotos, macOS-Zwischenablage (Screenshots/Text) und Apple-Mail-Nachrichten aus jeder App.
  - **Echtes PDF-Schwärzen (Redaction) & Komprimieren:** Automatische Erkennung sensibler Daten (IBAN, Steuer-ID, E-Mail, Telefon) + eigene Begriffe; entfernt Text per Apple `PDFKit` & 200-DPI-Flattening dauerhaft aus dem Text-Layer; zusätzlich 3-stufige PDF-Komprimierung vor dem Teilen.
  - **E-Mail-Import (`.eml` + Apple Mail):** Reiner lokaler RFC-5322/MIME-Parser für `.eml`-Dateien (inkl. automatischem Import & bidirektionaler Querverlinkung aller PDF-/Office-Anhänge) plus direkter 100 % lokaler Import aus Apple Mail (markierte Mails oder Postfach wie `DocVault-Inbox`) und eigenem E-Mail-Viewer.
  - **Split-View Dokumentenvergleich & Text-Diff:** Zwei Dokumente direkt im Viewer nebeneinander öffnen (z. B. alter vs. neuer Vertrag) oder per 1-Klick in den zeilenweisen **Text-Diff** mit Ähnlichkeitswert und Betrags-/Fixkosten-Delta umschalten.
- **Ollama-Steuerung, Tresor-Verwaltung & Backup:** Ollama lässt sich direkt in den Einstellungen starten/stoppen, ebenso Tresor-Speicherort, Finder-Abgleich, überwachter Eingangsordner (Hot-Folder) und 1-Klick-Backup.

## Projektstruktur

```text
docvault/
├── src/                           # React + TypeScript 3-Spalten-UI
│   ├── api.ts                     # Typisierte Tauri-Command-Aufrufe & Ordnerbaum-Helfer
│   ├── types.ts                   # Datenmodelle (1:1 zum Rust-Backend)
│   ├── App.tsx                    # Hauptansicht, Drag-and-Drop, Toasts, Theme
│   ├── styles.css                 # Helles & dunkles Designsystem
│   └── components/
│       ├── FolderTree.tsx         # Linke Spalte: Verschachtelter Ordnerbaum & Inbox-Zähler
│       ├── DocumentList.tsx       # Mittlere Spalte: FTS5-Suche, Status-Badges, Import-Zone
│       ├── DocumentInspector.tsx  # Rechte Spalte: KI-Prüf-Ansicht, Metadaten, Textvorschau
│       ├── FolderModal.tsx        # Ordner anlegen, umbenennen/beschreiben & verschieben
│       └── AiSettingsModal.tsx    # Lokaler Ollama-Status & Tresor-Infos
└── src-tauri/                     # Rust-Backend & Tauri v2 Konfiguration
    ├── migrations/001_initial.sql # Tabellen: folders, documents, ai_suggestions, documents_fts
    └── src/
        ├── db/mod.rs              # SQLite WAL-Setup & versionierte Migrationen
        ├── storage/mod.rs         # Tresor-Dateisystem, Typfilter, SHA-256, sicheres Verschieben
        ├── extractor/mod.rs       # Modulare Text-Extraktion + OcrProvider-Hook für Scan-PDFs
        ├── classifier/mod.rs      # Lokaler Ollama-Client (127.0.0.1) + Regel-Fallback
        └── commands/              # Tauri-Commands: folders, documents, search, classify
```

## Lokal starten

### Voraussetzungen
- [Rust & Cargo](https://rustup.rs/) (aktuelles Stable)
- [Node.js](https://nodejs.org/) (v20+ empfohlen)
- Plattform-Voraussetzungen für Tauri v2 (unter macOS: Xcode Command Line Tools)

### Entwicklungsmodus starten

```bash
cd docvault
npm install
npm run tauri dev
```

Beim ersten Start kannst du über **„Demo-Ordner & Beispieldaten“** (oder **„Demo-Daten anlegen“** oben rechts) sofort eine verschachtelte Ordnerstruktur mit KI-Beschreibungen und drei Beispieldokumenten im Posteingang anlegen, um Suche, KI-Vorschlag und Einsortierung direkt zu testen.

### Produktions-Build & Tests

```bash
# Frontend-Typprüfung & Bundle
npm run build

# Rust-Integrationstests (WAL, FTS5, SHA-256, Bildfilter, Rollback, Fallback-KI)
cd src-tauri && cargo test

# Native macOS-App bauen und direkt nach /Applications/DocVault.app installieren/aktualisieren
npm run install:app

# Alternativ nur natives Paket bauen (inkl. .dmg)
npm run tauri build
```

### Speicherort der lokalen Daten

Standardmäßig legt DocVault den Tresor (`vault/`) und die SQLite-Datenbank (`docvault.sqlite3`) im lokalen App-Datenverzeichnis des Betriebssystems ab (unter macOS z. B. `~/Library/Application Support/local.docvault.app/`).

Mit der Umgebungsvariable `DOCVAULT_DIR` kannst du beim Start einen eigenen lokalen Ordner festlegen:

```bash
DOCVAULT_DIR="$HOME/Dokumente/DocVault" npm run tauri dev
```

## Lokale Ollama-Instanz anbinden (optional)

DocVault funktioniert sofort ohne KI-Runtime über den integrierten **Regel-Fallback**, der Ordnernamen und das Feld `description` (Beschreibung/Stichwörter) gegen Dateiname und extrahierten Text abgleicht.

Für semantische Klassifizierung über ein lokales Sprachmodell:

1. **Ollama installieren** (z. B. über [ollama.com](https://ollama.com) oder `brew install ollama`).
2. **Ollama lokal starten** (lauscht standardmäßig auf `http://127.0.0.1:11434`):
   ```bash
   ollama serve
   ```
3. **Ein kompaktes, lokal schnelles Modell laden** (z. B. `llama3.2` oder `qwen2.5:7b`):
   ```bash
   ollama pull llama3.2
   ```
4. **In DocVault aktivieren:**
   - Klicke oben rechts auf die Status-Anzeige (**„Regel-Fallback (Ollama offline)“**).
   - Klicke auf **„Prüfen“** — erkannte lokale Modelle erscheinen direkt als anklickbare Chips.
   - Wähle dein Modell aus und speichere. DocVault erlaubt aus Datenschutzgründen **ausschließlich Loopback-Adressen** (`127.0.0.1` / `localhost`).

### Strukturiertes JSON-Antwortformat der KI

Sowohl Ollama (`format: "json"`) als auch der Regel-Fallback liefern strikt dieses Schema:

```json
{
  "suggested_folder_id": 2,
  "confidence": 0.86,
  "doc_date": "2026-03-14",
  "sender": "Stadtwerke Musterstadt GmbH",
  "reasoning": "Stromrechnung und Abschlag passen zu Finanzen/Rechnungen."
}
```

Dank des **Confidence-Gates** werden Dateien niemals blind verschoben oder überschrieben: Alle Vorschläge erscheinen in der Prüf-Ansicht (`Vorschlag annehmen`, `Anderen Ordner wählen`, `Ignorieren`).

## Lokales macOS OCR für gescannte PDFs

Auf macOS ist in `src-tauri/src/extractor/macos_ocr.m` und `src-tauri/src/extractor/mod.rs` automatisch der native **`MacOsVisionOcrProvider`** aktiv (Apple CoreGraphics + Vision Framework, 100 % offline, Hardware-beschleunigt, Deutsch & Englisch):

- Enthält eine `.pdf`-Datei keine auslesbare Textebene (`< 20` alphanumerische Zeichen), rendert DocVault automatisch bis zu 25 Seiten lokal und liest den Text über Apple Vision OCR aus.
- Der erkannte Text landet direkt im **FTS5-Volltextindex** und steht sofort der lokalen KI (Ollama / Regel-Fallback) zur Verfügung.
- Bereits früher importierte Dokumente lassen sich im rechten Inspector jederzeit über **„OCR / Neu lesen“** nachträglich auslesen.
