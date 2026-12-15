#!/usr/bin/env bash
# Rellena el cask de Homebrew (R4) con la versión y los sha256 de los .zip de
# una release, y lo deja en `desktop/dist/disk-use-analyzer.rb`, listo para
# copiarlo a `Casks/` del tap.
#
#   ./desktop/tools/generar-cask.sh v0.2.0
#
# Necesita los dos .zip que deja `empaquetar-release.sh` en `desktop/dist/`:
# el cask instala uno u otro según el Mac, así que sin uno de ellos no sirve.
# Los sha256 se calculan de esos ficheros: tienen que ser los mismos bytes que
# se suben a la release.
set -euo pipefail

VERSION="${1:-}"
[ -n "$VERSION" ] || { echo "Uso: $0 vX.Y.Z" >&2; exit 1; }
case "$VERSION" in v*) ;; *) VERSION="v$VERSION" ;; esac
NUMERO="${VERSION#v}"
if ! printf '%s' "$NUMERO" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
  echo "\"$VERSION\" no es una versión X.Y.Z." >&2
  exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DIST="${DIST:-$REPO_ROOT/desktop/dist}"
PLANTILLA="$REPO_ROOT/packaging/homebrew/disk-use-analyzer.rb"

suma() {
  local zip="$DIST/DiskUseAnalyzer-${VERSION}-macos-$1.zip"
  [ -f "$zip" ] || { echo "Falta $zip" >&2; exit 1; }
  shasum -a 256 "$zip" | cut -d' ' -f1
}
ARM64="$(suma arm64)"
X86_64="$(suma x86_64)"

mkdir -p "$DIST"
sed -e "s/REEMPLAZAR_VERSION/$NUMERO/" \
    -e "s/REEMPLAZAR_SHA256_ARM64/$ARM64/" \
    -e "s/REEMPLAZAR_SHA256_X86_64/$X86_64/" \
    "$PLANTILLA" > "$DIST/disk-use-analyzer.rb"
if grep -q REEMPLAZAR "$DIST/disk-use-analyzer.rb"; then
  echo "Quedó algún REEMPLAZAR sin rellenar en el cask." >&2
  exit 1
fi
echo "▸ Listo: $DIST/disk-use-analyzer.rb ($VERSION)"
