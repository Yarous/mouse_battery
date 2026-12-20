#!/bin/sh
# Exercise upgrades and release downloads without touching the desktop or network.
set -eu

tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
cp install.sh "$tmp/"
cp "${1:-${CARGO_TARGET_DIR:-target}/release/mouse-battery}" "$tmp/mouse-battery"
cd "$tmp"
export XDG_BIN_HOME="$tmp/install dir"
export PATH="$XDG_BIN_HOME:$PATH"
mkdir "$XDG_BIN_HOME"
installed="$XDG_BIN_HOME/mouse-battery"

run_installer() { sh install.sh --no-panel --no-udev "$@"; }
expect_failure() {
    expected=$1
    shift
    if run_installer "$@" >"$tmp/log" 2>&1; then
        printf 'Unexpected success for %s\n' "$*" >&2
        exit 1
    fi
    if ! grep -Fq "$expected" "$tmp/log"; then
        cat "$tmp/log" >&2
        exit 1
    fi
    cmp mouse-battery "$installed"
}

# A broken previous install on PATH must not interfere with a bare local filename.
printf '#!/bin/sh\nexit 1\n' > "$installed"
chmod +x "$installed"
run_installer --local mouse-battery
cmp mouse-battery "$installed"
"$installed" --json
expect_failure "does not identify itself" --local /bin/true
expect_failure "Choose only one" --build --local mouse-battery

# Supply curl with a local release fixture, including its checksum manifest.
cat > "$XDG_BIN_HOME/curl" <<'MOCK'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
    case "$1" in
        https://*/releases/download/*) asset=${1##*/} ;;
        -o) cp "$asset" "$2"; exit ;;
    esac
    shift
done
exit 1
MOCK
chmod +x "$XDG_BIN_HOME/curl"
tag=v$("$installed" --version | cut -d' ' -f2)
case "$(uname -m)" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) echo "Skipping download checks on a source-only architecture."; exit 0 ;;
esac
archive="mouse-battery-$arch-linux.tar.gz"
tar -czf "$archive" mouse-battery
sha256sum "$archive" > SHA256SUMS
run_installer --version "$tag"
expect_failure "Expected a release tag" --version v1.0.0.0
expect_failure "Expected v999.999.999" --version v999.999.999
printf '%064d  %s\n' 0 "$archive" > SHA256SUMS
expect_failure "failed its checksum" --version "$tag"
