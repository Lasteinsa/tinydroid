#!/usr/bin/env bash
# Build Tinydroid for Linux without embedding mutable image overlays and stage binary + pre-warmed image in target/linux-stage.
set -euo pipefail

R=$(cd "$(dirname "$0")/.." && pwd)
cd "$R"

if [ "${EUID:-$(id -u)}" -eq 0 ]; then
    echo "error: do not run build-linux.sh as root; build as your user first, then run sudo ./tools/install-linux.sh --no-build" >&2
    exit 1
fi

SETUP=0
SETUP_YES=0
FORCE_JAVA=0
PORTABLE=0
QUICK=0
NO_WARM=0
SKIP_TESTS=0

usage() {
    cat <<'EOF'
Usage: tools/build-linux.sh [options]
  --setup       Run tools/dev/siapkan.sh interactively if image/ is missing
  --setup-yes   Run tools/dev/siapkan.sh -y if image/ is missing
  --java        Rebuild Java services and Home app via tools/dev/java.sh
  --portable    Use x86-64-v2 baseline instead of -C target-cpu=native
  --quick       Build the quick profile instead of release (--no-default-features)
  --no-warm     Skip pre-warming classes-*.idx and facts-*.idx in staged image
  --skip-tests  Skip cargo test -p tinydroid
  -h, --help    Show this help
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --setup) SETUP=1 ;;
        --setup-yes) SETUP=1; SETUP_YES=1 ;;
        --java) FORCE_JAVA=1 ;;
        --portable) PORTABLE=1 ;;
        --quick) QUICK=1 ;;
        --no-warm) NO_WARM=1 ;;
        --skip-tests) SKIP_TESTS=1 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

PATH="$PATH:/usr/sbin:/sbin"
for cmd in cargo python3; do
    command -v "$cmd" >/dev/null || { echo "error: missing required build tool: $cmd" >&2; exit 1; }
done

LD_CACHE=$(ldconfig -p 2>/dev/null || true)
if [ -n "$LD_CACHE" ]; then
    for so in libwayland-client.so.0 libdecor-0.so.0 libxkbcommon.so.0 libpulse-simple.so.0; do
        case "$LD_CACHE" in
            *"$so"*) ;;
            *) echo "warning: runtime library $so not found (--window audio/UI needs it)" >&2 ;;
        esac
    done
fi

if [ ! -d image/system ]; then
    if [ "$SETUP" -eq 1 ]; then
        if [ "$SETUP_YES" -eq 1 ]; then
            bash tools/dev/siapkan.sh -y
        else
            bash tools/dev/siapkan.sh
        fi
    else
        echo "error: image/system not found; run 'bash tools/dev/siapkan.sh' or pass --setup" >&2
        exit 1
    fi
fi

NEED_JAVA="$FORCE_JAVA"
if [ ! -f image/system/framework/tinydroid.dex ] || [ ! -f image/system/app/home.apk ]; then
    NEED_JAVA=1
fi
if [ "$NEED_JAVA" -eq 1 ]; then
    for cmd in java javac zip unzip clang ld.lld; do
        command -v "$cmd" >/dev/null || { echo "error: missing Java/NDK build tool: $cmd" >&2; exit 1; }
    done
    bash tools/dev/java.sh
fi

# System installs mount image/ read-only, so disable self-patching (own.zip).
unset TINYDROID_OWN

if [ "$SKIP_TESTS" -eq 0 ]; then
    echo "==> Running host unit tests..."
    cargo test -p tinydroid
fi

ARCH=$(uname -m)
if [ "$QUICK" -eq 1 ]; then
    echo "==> Building tinydroid (quick profile)..."
    cargo build --profile quick -p tinydroid
    BIN="target/quick/tinydroid"
elif [ "$PORTABLE" -eq 0 ] && [ "$ARCH" = "x86_64" ]; then
    echo "==> Building tinydroid (release, target-cpu=native)..."
    cargo build --release -p tinydroid --no-default-features \
        --config 'target.x86_64-unknown-linux-gnu.rustflags=["-C", "target-cpu=native"]'
    BIN="target/release/tinydroid"
else
    echo "==> Building tinydroid (release, portable)..."
    cargo build --release -p tinydroid --no-default-features
    BIN="target/release/tinydroid"
fi

[ -x "$BIN" ] || { echo "error: expected binary missing at $BIN" >&2; exit 1; }

STAGE="target/linux-stage"
STAGE_NEW="$STAGE.new.$$"
WARM_DATA=""
cleanup() {
    rm -rf "$STAGE_NEW"
    [ -z "$WARM_DATA" ] || rm -rf "$WARM_DATA"
}
trap cleanup EXIT

echo "==> Staging binary and system image..."
rm -rf "$STAGE_NEW"
mkdir -p "$STAGE_NEW"
install -m 755 "$BIN" "$STAGE_NEW/tinydroid"
cp -a image "$STAGE_NEW/image"
python3 -B tools/arrange.py "$STAGE_NEW/image"

if [ "$NO_WARM" -eq 0 ]; then
    echo "==> Pre-warming framework indices into staged image..."
    WARM_DATA=$(mktemp -d)
    timeout 45 "$STAGE_NEW/tinydroid" --sys "$STAGE_NEW/image" --data "$WARM_DATA" --no-adb --no-stats --script "wait 12000" >/dev/null
    for x in classes facts; do
        idx=$(ls -S "$WARM_DATA/data/cache/$x"-*.idx 2>/dev/null | head -n 1 || true)
        [ -n "$idx" ] || { echo "error: pre-warming did not produce $x-*.idx" >&2; exit 1; }
        rm -f "$STAGE_NEW/image/system/framework/$x"-*.idx
        mv "$idx" "$STAGE_NEW/image/system/framework/"
    done
    mkdir -p "$STAGE_NEW/image/system/etc/apps"
    for f in system-app-home.apk.txt system-app-home.apk.png; do
        [ -f "$WARM_DATA/data/system/apps/$f" ] && mv "$WARM_DATA/data/system/apps/$f" "$STAGE_NEW/image/system/etc/apps/" || true
    done
    rm -rf "$WARM_DATA"
    WARM_DATA=""
fi

find "$STAGE_NEW/image" -type d -exec chmod 755 {} +
find "$STAGE_NEW/image" -type f -exec chmod 644 {} +

STAGE_OLD="$STAGE.old.$$"
rm -rf "$STAGE_OLD"
if [ -e "$STAGE" ]; then
    mv "$STAGE" "$STAGE_OLD"
fi
mv "$STAGE_NEW" "$STAGE"
rm -rf "$STAGE_OLD"

echo "Staged Linux build at $R/$STAGE"
