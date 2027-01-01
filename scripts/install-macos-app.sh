#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="DocVault.app"
BUILD_APP="$ROOT_DIR/src-tauri/target/release/bundle/macos/$APP_NAME"
TARGET_APP="/Applications/$APP_NAME"

cd "$ROOT_DIR"

echo "==> Baue Release-Bundle ($APP_NAME)..."
npm run tauri build -- --bundles app

if [[ ! -d "$BUILD_APP" ]]; then
  echo "Fehler: Gebautes Bundle nicht gefunden unter: $BUILD_APP" >&2
  exit 1
fi

# Beende eine eventuell laufende DocVault-Instanz sauber vor dem Ueberschreiben
if pgrep -f "/Applications/DocVault.app/Contents/MacOS/" >/dev/null 2>&1; then
  echo "==> Beende laufende DocVault-Instanz..."
  osascript -e 'tell application "DocVault" to quit' >/dev/null 2>&1 || true
  sleep 1
fi

echo "==> Installiere nach $TARGET_APP..."
rm -rf "$TARGET_APP"
ditto "$BUILD_APP" "$TARGET_APP"

# Ad-hoc Signatur fuer sauberen Start auf Apple Silicon
codesign --force --deep --sign - "$TARGET_APP" >/dev/null 2>&1 || true
touch "$TARGET_APP"

echo "==> Fertig! $TARGET_APP wurde erfolgreich aktualisiert."
