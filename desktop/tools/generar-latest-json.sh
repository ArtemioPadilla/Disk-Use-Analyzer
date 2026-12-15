#!/usr/bin/env bash
# Junta los artefactos del actualizador de las dos arquitecturas en
# `desktop/dist/latest.json`, el fichero que consulta la app (R2).
#
#   ./desktop/tools/generar-latest-json.sh v0.2.0
#
# Lee las firmas que deja `empaquetar-release.sh` con la clave del
# actualizador: `desktop/dist/DiskUseAnalyzer-<version>-macos-<arch>.app.tar.gz.sig`.
# Si falta una arquitectura se genera sin ella (esos Macs no verán la versión)
# y se avisa. `latest.json` se sube como un asset más de la release; la app lo
# pide en `releases/latest/download/latest.json`, que GitHub resuelve a la
# última release que no es prerrelease.
set -euo pipefail

VERSION="${1:-}"
[ -n "$VERSION" ] || { echo "Uso: $0 vX.Y.Z" >&2; exit 1; }
case "$VERSION" in v*) ;; *) VERSION="v$VERSION" ;; esac
NUMERO="${VERSION#v}"
# Solo X.Y.Z: la app nunca ofrece una prerrelease, así que anunciarla en
# latest.json no serviría de nada.
if ! printf '%s' "$NUMERO" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
  echo "\"$VERSION\" no es una versión X.Y.Z (las prerreleases no se anuncian)." >&2
  exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DIST="${DIST:-$REPO_ROOT/desktop/dist}"
REPO="ArtemioPadilla/Disk-Use-Analyzer"
DESCARGAS="https://github.com/$REPO/releases/download/$VERSION"

PLATAFORMAS=""
for ARCH in arm64 x86_64; do
  case "$ARCH" in
    arm64)  CLAVE="darwin-aarch64" ;;
    x86_64) CLAVE="darwin-x86_64" ;;
  esac
  ARCHIVO="DiskUseAnalyzer-${VERSION}-macos-${ARCH}.app.tar.gz"
  SIG="$DIST/$ARCHIVO.sig"
  if [ ! -f "$SIG" ] || [ ! -f "$DIST/$ARCHIVO" ]; then
    echo "  Aviso: falta $ARCHIVO (o su .sig): los Macs $ARCH no verán $VERSION." >&2
    continue
  fi
  # El contenido del .sig, tal cual: una línea en base64.
  FIRMA="$(tr -d '\r\n' < "$SIG")"
  if ! printf '%s' "$FIRMA" | grep -Eq '^[A-Za-z0-9+/]+=*$'; then
    echo "$SIG no parece una firma de \`tauri signer\` (base64 en una línea)." >&2
    exit 1
  fi
  [ -z "$PLATAFORMAS" ] || PLATAFORMAS="$PLATAFORMAS,"
  PLATAFORMAS="$PLATAFORMAS
    \"$CLAVE\": {
      \"signature\": \"$FIRMA\",
      \"url\": \"$DESCARGAS/$ARCHIVO\"
    }"
done
[ -n "$PLATAFORMAS" ] || { echo "No hay ningún artefacto del actualizador en $DIST." >&2; exit 1; }

FECHA="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
mkdir -p "$DIST"
cat > "$DIST/latest.json" <<JSON
{
  "version": "$NUMERO",
  "notes": "https://github.com/$REPO/releases/tag/$VERSION",
  "pub_date": "$FECHA",
  "platforms": {$PLATAFORMAS
  }
}
JSON
echo "▸ Listo: $DIST/latest.json"
