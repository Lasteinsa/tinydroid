#!/usr/bin/env bash
# Atomic FHS/XDG installer and uninstaller for Tinydroid on Linux.
set -euo pipefail

R=$(cd "$(dirname "$0")/.." && pwd)
cd "$R"

PREFIX="/usr/local"
NO_BUILD=0
UNINSTALL=0
BUILD_ARGS=()

usage() {
    cat <<'EOF'
Usage: tools/install-linux.sh [options]
  --prefix DIR    Install prefix (default: /usr/local)
  --user          Install to ~/.local without root privileges
  --no-build      Install from existing target/linux-stage/ without building
  --uninstall     Remove installed Tinydroid files (preserves user storage/)
  --portable      Passed to build-linux.sh
  --quick         Passed to build-linux.sh
  --java          Passed to build-linux.sh
  --setup         Passed to build-linux.sh
  --setup-yes     Passed to build-linux.sh
  --no-warm       Passed to build-linux.sh
  --skip-tests    Passed to build-linux.sh
  -h, --help      Show this help
Environment:
  DESTDIR         Staging root prepended to PREFIX (for packaging)
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            [ $# -ge 2 ] || { echo "error: --prefix requires a directory" >&2; exit 2; }
            PREFIX="$2"; shift ;;
        --prefix=*) PREFIX="${1#*=}" ;;
        --user) PREFIX="$HOME/.local" ;;
        --no-build) NO_BUILD=1 ;;
        --uninstall) UNINSTALL=1 ;;
        --portable|--quick|--java|--setup|--setup-yes|--no-warm|--skip-tests) BUILD_ARGS+=("$1") ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

PREFIX="${PREFIX%/}"
if [ -z "$PREFIX" ]; then
    echo "error: invalid prefix" >&2
    exit 2
fi

if [ "$UNINSTALL" -eq 0 ] && [ "$NO_BUILD" -eq 0 ]; then
    if [ "${EUID:-$(id -u)}" -eq 0 ]; then
        echo "error: do not run build under sudo; run ./tools/build-linux.sh first, then sudo $0 --no-build --prefix $PREFIX" >&2
        exit 1
    fi
    bash "$R/tools/build-linux.sh" "${BUILD_ARGS[@]}"
fi

ROOT_DIR="${DESTDIR:-}${PREFIX}"
check_dir="$ROOT_DIR"
while [ ! -e "$check_dir" ] && [ "$check_dir" != "/" ] && [ "$check_dir" != "." ]; do
    check_dir=$(dirname "$check_dir")
done

if [ ! -w "$check_dir" ] && [ "${EUID:-$(id -u)}" -ne 0 ]; then
    cmd=(sudo --)
    if [ -n "${DESTDIR:-}" ]; then
        cmd+=(env "DESTDIR=$DESTDIR")
    fi
    cmd+=("$0" --no-build --prefix "$PREFIX")
    if [ "$UNINSTALL" -eq 1 ]; then
        cmd+=(--uninstall)
    fi
    exec "${cmd[@]}"
fi

BIN_DIR="$ROOT_DIR/bin"
SHARE_DIR="$ROOT_DIR/share/tinydroid"
LIC_DIR="$ROOT_DIR/share/licenses/tinydroid"
APP_DIR="$ROOT_DIR/share/applications"
ICON_DIR="$ROOT_DIR/share/icons/hicolor/scalable/apps"

refresh_desktop() {
    [ -z "${DESTDIR:-}" ] || return 0
    command -v update-desktop-database >/dev/null && update-desktop-database "$APP_DIR" 2>/dev/null || true
    command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t -f "$ROOT_DIR/share/icons/hicolor" 2>/dev/null || true
}

if [ "$UNINSTALL" -eq 1 ]; then
    rm -f "$BIN_DIR/tinydroid" "$APP_DIR/tinydroid.desktop" "$ICON_DIR/tinydroid.svg"
    rm -rf "$SHARE_DIR/image" "$LIC_DIR"
    rmdir "$SHARE_DIR" 2>/dev/null || true
    refresh_desktop
    echo "Removed Tinydroid from $ROOT_DIR (user data under ${XDG_DATA_HOME:-$HOME/.local/share}/tinydroid/storage left untouched)."
    exit 0
fi

STAGE="$R/target/linux-stage"
[ -x "$STAGE/tinydroid" ] && [ -d "$STAGE/image/system" ] || {
    echo "error: staged build missing at $STAGE; run ./tools/build-linux.sh first" >&2
    exit 1
}

TMP_BIN="$BIN_DIR/.tinydroid.new.$$"
TMP_IMG="$SHARE_DIR/image.new.$$"
TMP_DESK="$APP_DIR/.tinydroid.desktop.new.$$"
OLD_IMG="$SHARE_DIR/image.old.$$"
cleanup() {
    rm -f "$TMP_BIN" "$TMP_DESK"
    rm -rf "$TMP_IMG"
}
trap cleanup EXIT

install -d -m 755 "$BIN_DIR" "$SHARE_DIR" "$LIC_DIR" "$APP_DIR" "$ICON_DIR"

install -m 755 "$STAGE/tinydroid" "$TMP_BIN"
mv -f "$TMP_BIN" "$BIN_DIR/tinydroid"

rm -rf "$TMP_IMG" "$OLD_IMG"
cp -a "$STAGE/image" "$TMP_IMG"
find "$TMP_IMG" -type d -exec chmod 755 {} +
find "$TMP_IMG" -type f -exec chmod 644 {} +
if [ "${EUID:-$(id -u)}" -eq 0 ]; then
    chown -hR root:root "$TMP_IMG"
fi
if [ -e "$SHARE_DIR/image" ]; then
    mv "$SHARE_DIR/image" "$OLD_IMG"
fi
mv "$TMP_IMG" "$SHARE_DIR/image"
rm -rf "$OLD_IMG"

install -m 644 "$R/LICENSE" "$LIC_DIR/LICENSE"
install -m 644 "$R/NOTICE" "$LIC_DIR/NOTICE"
install -m 644 "$R/assets/mascot.svg" "$ICON_DIR/tinydroid.svg"

case "$PREFIX" in
    *[[:space:]]*) EXEC_LINE="\"$PREFIX/bin/tinydroid\" %f" ;;
    *) EXEC_LINE="$PREFIX/bin/tinydroid %f" ;;
esac

cat > "$TMP_DESK" <<EOF
[Desktop Entry]
Type=Application
Name=Tinydroid
Comment=Lightweight Android 11 compatibility layer
Exec=$EXEC_LINE
Icon=tinydroid
Terminal=false
Categories=System;Emulator;
MimeType=application/vnd.android.package-archive;
StartupNotify=true
StartupWMClass=tinydroid
EOF
chmod 644 "$TMP_DESK"
mv -f "$TMP_DESK" "$APP_DIR/tinydroid.desktop"

refresh_desktop

echo "Installed Tinydroid to $ROOT_DIR"
if [ -z "${DESTDIR:-}" ]; then
    echo "Run: $PREFIX/bin/tinydroid"
fi
