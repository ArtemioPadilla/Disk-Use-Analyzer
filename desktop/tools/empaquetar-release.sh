#!/usr/bin/env bash
# Construye el artefacto distribuible de la app de bandeja, de principio a fin.
#
#   ./desktop/tools/empaquetar-release.sh [--arch arm64|x86_64] [version]
#
# Deja en `desktop/dist/` un .zip por arquitectura, listo para subir:
# `DiskUseAnalyzer-<version>-macos-<arch>.zip`. Intel y Apple Silicon van en
# dos .zip y no en un binario universal: el motor Python no se une con `lipo`,
# y dos motores en un mismo .app duplicarían su tamaño.
#
# Con la clave del actualizador (`TAURI_SIGNING_PRIVATE_KEY`, ver el runbook,
# "Publicar una versión") deja además `…-macos-<arch>.app.tar.gz` y su `.sig`,
# lo que descarga la autoactualización. `generar-latest-json.sh` junta los de
# las dos arquitecturas en `latest.json`.
set -euo pipefail

ARCH="arm64"
VERSION=""
while [ $# -gt 0 ]; do
  case "$1" in
    --arch) ARCH="${2:-}"; shift 2 || { echo "Falta el valor de --arch" >&2; exit 1; } ;;
    --arch=*) ARCH="${1#--arch=}"; shift ;;
    -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
    -*) echo "Argumento desconocido: $1" >&2; exit 1 ;;
    *) VERSION="$1"; shift ;;
  esac
done
case "$ARCH" in
  arm64)  TRIPLE="aarch64-apple-darwin" ;;
  x86_64) TRIPLE="x86_64-apple-darwin" ;;
  *) echo "Arquitectura no soportada: $ARCH (arm64 o x86_64)" >&2; exit 1 ;;
esac

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_ROOT"
CONF="desktop/src-tauri/tauri.conf.json"
# La versión de la app es la de tauri.conf.json: es la que compara el
# actualizador. El nombre del .zip la repite.
VERSION_CONF="$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$CONF")"
VERSION="${VERSION:-v$VERSION_CONF}"
case "$VERSION" in v*) ;; *) VERSION="v$VERSION" ;; esac

APP="desktop/src-tauri/target/$TRIPLE/release/bundle/macos/Disk Use Analyzer.app"
DESTINO="desktop/dist"
BASE="DiskUseAnalyzer-${VERSION}-macos-${ARCH}"
ZIP="$DESTINO/$BASE.zip"

# rustup instala cargo en ~/.cargo/bin, que no está en el PATH de un shell no
# interactivo. Sin esto, `tauri build` falla con un críptico "failed to run
# 'cargo metadata'".
if ! command -v cargo >/dev/null 2>&1; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
command -v cargo >/dev/null 2>&1 || { echo "No encuentro cargo. Instálalo: https://rustup.rs" >&2; exit 1; }
if command -v rustup >/dev/null 2>&1 \
   && ! (cd desktop/src-tauri && rustup target list --installed) | grep -qx "$TRIPLE"; then
  echo "Falta el destino de Rust $TRIPLE. Instálalo con:" >&2
  echo "  (cd desktop/src-tauri && rustup target add $TRIPLE)" >&2
  exit 1
fi

# La firma. Con el certificado "Disk Analyzer Dev" en el llavero (R1) se firma
# con él: da una identidad estable, y macOS deja de retirar el Acceso total al
# disco en cada build y en cada actualización (lo ata a la firma, y la ad hoc
# cambia con cada compilación). Sin él, ad hoc como antes. Ver
# docs/runbooks/app-bandeja.md, "Firma".
#
# Sin `-v`: un certificado autofirmado sale como CSSMERR_TP_NOT_TRUSTED y `-v`
# solo lista las identidades "válidas", aunque `codesign` firma con él igual.
IDENTIDAD="${FIRMA_IDENTIDAD:-Disk Analyzer Dev}"
if security find-identity -p codesigning 2>/dev/null | grep -Fq "\"$IDENTIDAD\""; then
  FIRMA="$IDENTIDAD"
else
  FIRMA="-"
fi

# El actualizador (R2). Su clave privada no está en el repositorio: la pone
# quien publica, en `TAURI_SIGNING_PRIVATE_KEY` (el contenido o la ruta del
# fichero). Sin ella, el .zip sale igual y sin artefactos del actualizador.
ACTUALIZADOR=0
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  ACTUALIZADOR=1
  # Una actualización firmada ad hoc se instalaría con otra identidad, y
  # macOS retiraría el Acceso total al disco a todos los que actualicen.
  if [ "$FIRMA" = "-" ]; then
    echo "Hay clave del actualizador pero no el certificado \"$IDENTIDAD\"." >&2
    echo "Una actualización firmada ad hoc le quitaría a cada usuario el Acceso" >&2
    echo "total al disco. Crea el certificado (runbook, \"Firma\") o quita la clave." >&2
    exit 1
  fi
  # Si latest.json anuncia una versión y la app dice otra, la app ofrecería
  # la misma actualización una y otra vez.
  if [ "$VERSION" != "v$VERSION_CONF" ]; then
    echo "La versión pedida ($VERSION) no es la de $CONF (v$VERSION_CONF)." >&2
    echo "Sube \"version\" en $CONF (y en Cargo.toml) antes de publicar." >&2
    exit 1
  fi
  if ! grep -q '"pubkey": "[A-Za-z0-9+/=]\{20,\}"' "$CONF"; then
    echo "Falta la clave pública del actualizador en $CONF (plugins.updater.pubkey)." >&2
    echo "Sin ella, la app publicada tendría el actualizador apagado." >&2
    exit 1
  fi
elif [ "$VERSION" != "v$VERSION_CONF" ]; then
  echo "  Aviso: el .zip se llamará $VERSION, pero la app dirá v$VERSION_CONF." >&2
fi

# Mach-O dentro de un directorio: los binarios del motor (el intérprete, las
# extensiones .so y .dylib).
binarios() {
  find "$1" -type f \( -name "*.so" -o -name "*.dylib" -o -perm -u+x \) 2>/dev/null \
    | while read -r f; do
        if file -b "$f" | grep -q "Mach-O"; then
          printf '%s\n' "$f"
        fi
      done
}

echo "▸ 1/4 Preparando el motor autocontenido ($ARCH)"
./desktop/tools/preparar-motor.sh --arch "$ARCH"

echo "▸ 2/4 Compilando la .app para $TRIPLE"
EXTRA=()
if [ "$FIRMA" != "-" ]; then
  # De dentro hacia fuera: los binarios del motor se firman antes de que Tauri
  # los copie al bundle, y Tauri firma el ejecutable y el bundle al final con
  # la misma identidad (`APPLE_SIGNING_IDENTITY`). Así el .app que comprime
  # el actualizador ya es el definitivo: el .zip y la actualización llevan
  # exactamente la misma app. `bundle.macOS.hardenedRuntime` está a false en
  # tauri.conf.json, como en la firma a mano del runbook.
  echo "  Firmando el motor con \"$FIRMA\""
  binarios desktop/src-tauri/resources/engine | while read -r f; do
    codesign --force --timestamp=none -s "$FIRMA" "$f"
  done
  export APPLE_SIGNING_IDENTITY="$FIRMA"
fi
if [ "$ACTUALIZADOR" = 1 ]; then
  # `bundle.createUpdaterArtifacts` solo aquí: en tauri.conf.json haría
  # fallar cualquier `tauri build` sin la clave privada.
  EXTRA+=(--config "$REPO_ROOT/desktop/src-tauri/tauri.actualizador.conf.json")
fi
# `${EXTRA[@]+…}`: el bash 3.2 de macOS da un array vacío por no definido con `set -u`.
(cd desktop && npm run tauri build -- --bundles app --target "$TRIPLE" ${EXTRA[@]+"${EXTRA[@]}"})

# Tauri sin identidad deja el ejecutable con la firma del enlazador, pero NO
# firma el bundle: queda sin `_CodeSignature` y con "Sealed Resources=none", y
# `codesign --verify` lo rechaza con "code has no resources but signature
# indicates they must be present". macOS puede llegar a matar una app en ese
# estado por considerarla dañada, así que se firma ad hoc aquí.
#
# De dentro hacia fuera, no con `--deep`: `--deep` firma lo anidado con las
# mismas opciones que el contenedor, que casi nunca es lo que quieres, y Apple
# lo desaconseja para firmar (solo para verificar).
if [ "$FIRMA" = "-" ]; then
  echo "▸ 3/4 Firmando ad hoc, de dentro hacia fuera (sin \"$IDENTIDAD\": el permiso de disco se perderá en cada build)"
  binarios "$APP/Contents/Resources" | while read -r f; do
    codesign --force --timestamp=none -s - "$f" 2>/dev/null || true
  done
  codesign --force --timestamp=none -s - "$APP"
else
  echo "▸ 3/4 Firmada por Tauri con \"$FIRMA\""
fi
codesign --verify --deep --strict "$APP"
echo "  ✓ firma válida ($FIRMA)"
# Un .app de Intel con el motor de Apple Silicon (o al revés) abre, pero no
# analiza nada.
MOTOR_ARCH="$(cat "$APP/Contents/Resources/resources/engine/ARCH" 2>/dev/null || echo "?")"
if [ "$MOTOR_ARCH" != "$ARCH" ]; then
  echo "El motor empaquetado es de \"$MOTOR_ARCH\" y la app de $ARCH." >&2
  exit 1
fi

echo "▸ 4/4 Comprimiendo"
mkdir -p "$DESTINO"
rm -f "$ZIP"
# `ditto`, no `zip`: conserva los metadatos y permisos de macOS, sin los cuales
# la .app llega rota al otro lado.
ditto -c -k --keepParent --sequesterRsrc "$APP" "$ZIP"

if [ "$ACTUALIZADOR" = 1 ]; then
  # Lo que descarga el actualizador: el mismo .app, en tar.gz, y su firma.
  # Se renombran con la arquitectura porque Tauri los llama igual para las dos.
  ORIGEN="$(dirname "$APP")/Disk Use Analyzer.app.tar.gz"
  cp "$ORIGEN" "$DESTINO/$BASE.app.tar.gz"
  cp "$ORIGEN.sig" "$DESTINO/$BASE.app.tar.gz.sig"
fi

echo
echo "▸ Listo: $ZIP ($(du -h "$ZIP" | cut -f1))"
if [ "$ACTUALIZADOR" = 1 ]; then
  echo "  Actualizador: $DESTINO/$BASE.app.tar.gz y .sig"
  echo "  Con las dos arquitecturas hechas: ./desktop/tools/generar-latest-json.sh $VERSION"
fi
echo "  Sin firmar con Developer ID y sin notarizar: Gatekeeper bloqueará el"
echo "  doble clic. Se abre con clic derecho → Abrir."
