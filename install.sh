#!/bin/sh
# Install a published Mouse Battery binary and optionally set up a panel.
set -eu

repo=https://github.com/Yarous/mouse_battery
release="$repo/releases/latest/download"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
panel=auto
rules=auto
source=
tag=
usb_failed=no

die() { printf '%s\n' "$*" >&2; exit 1; }

select_source() {
    [ -z "$source" ] || die "Choose only one of --version, --build or --local."
    source=$1
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --version)
            select_source download
            [ "$#" -ge 2 ] || die "Missing release tag after --version."
            case "$2" in *[!v0-9.]*) die "Expected a release tag in vMAJOR.MINOR.PATCH format." ;; esac
            printf '%s\n' "$2" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' ||
                die "Expected a release tag in vMAJOR.MINOR.PATCH format."
            tag=$2
            release="$repo/releases/download/$tag"
            shift ;;
        --build) select_source build ;;
        --local)
            select_source local
            [ "$#" -ge 2 ] || die "Missing local binary path after --local."
            local_binary=$2
            shift ;;
        --no-panel) panel=no ;;
        --udev) rules=yes ;;
        --no-udev) rules=no ;;
        --help|-h)
            cat <<'HELP'
Usage: sh install.sh [--version vMAJOR.MINOR.PATCH | --build | --local FILE] [--no-panel] [--udev | --no-udev]
Installs in ${XDG_BIN_HOME:-$HOME/.local/bin}. Run without sudo.
HELP
            exit 0 ;;
        *) die "Unknown argument: $1. Use --help." ;;
    esac
    shift
done

[ "$(uname -s)" = Linux ] || die "Mouse Battery currently supports Linux."
[ "$(id -u)" != 0 ] || die "Run the installer as your desktop user. It asks separately about USB permissions."
case "$bin_dir" in /*) ;; *) die "XDG_BIN_HOME must be an absolute path." ;; esac

interactive=no
if ( : </dev/tty ) 2>/dev/null; then interactive=yes; fi

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 2 "$1" -o "$2"
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$1" -O "$2"
    else
        die "Install curl or wget to download a release."
    fi
}

tmp=$(mktemp -d)
staged=
cleanup() {
    [ -z "$staged" ] || rm -f -- "$staged"
    rm -rf -- "$tmp"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

case "${source:-download}" in
    download)
        case "$(uname -m)" in
            x86_64|amd64) arch=x86_64 ;;
            aarch64|arm64) arch=aarch64 ;;
            *) die "Published builds are available for x86_64 and AArch64. Use sh install.sh --build on other Linux architectures." ;;
        esac
        asset="mouse-battery-$arch-linux.tar.gz"
        printf 'Downloading Mouse Battery for %s…\n' "$arch"
        fetch "$release/SHA256SUMS" "$tmp/SHA256SUMS" ||
            die "Could not download release checksums. From a source checkout, use sh install.sh --build."
        fetch "$release/$asset" "$tmp/$asset" || die "Could not download $asset."
        awk -v asset="$asset" 'NF == 2 && $2 == asset { print $1 "  " asset }' "$tmp/SHA256SUMS" > "$tmp/selected.sha256"
        [ -s "$tmp/selected.sha256" ] || die "The release checksum list does not contain $asset."
        (cd "$tmp" && sha256sum -c selected.sha256) || die "The release archive failed its checksum."
        tar -xzf "$tmp/$asset" -C "$tmp" mouse-battery || die "Could not unpack the Mouse Battery binary."
        binary="$tmp/mouse-battery" ;;
    build)
        command -v cargo >/dev/null 2>&1 || die "Install Rust and Cargo, then rerun from the Mouse Battery source checkout."
        printf '%s\n' "Building Mouse Battery…"
        # Let Cargo locate the artifact even with a custom build target or directory.
        cargo install --quiet --locked --path . --bin mouse-battery --root "$tmp" --no-track
        binary="$tmp/bin/mouse-battery" ;;
    local) binary=$local_binary ;;
esac

[ -f "$binary" ] || die "Could not find the executable at $binary."
mkdir -p -- "$bin_dir"
destination="$bin_dir/mouse-battery"
[ ! -d "$destination" ] || die "$destination is a directory."
staged=$(mktemp "$bin_dir/.mouse-battery.XXXXXX")
install -m 0755 -- "$binary" "$staged"
# Test the exact file that will replace the current installation, without a PATH lookup.
version=$("$staged" --version) || die "That executable could not run on this system."
case "$version" in
    "mouse-battery "[0-9]*) ;;
    *) die "The executable does not identify itself as Mouse Battery." ;;
esac
[ -z "$tag" ] || [ "$version" = "mouse-battery ${tag#v}" ] || die "Expected $tag, got $version."
# Keep the previous executable if the upgrade cannot generate its USB rules.
generated_rules="$tmp/70-mouse-battery.rules"
if [ "$rules" != no ]; then
    if ! "$staged" --udev-rules > "$generated_rules" || [ ! -s "$generated_rules" ]; then
        die "Could not generate USB rules. Rerun with --no-udev to skip them."
    fi
fi
printf '%s\n' "$version"
mv -f -- "$staged" "$destination"
staged=
printf 'Installed %s\n' "$destination"

rule=/etc/udev/rules.d/70-mouse-battery.rules
privileged() {
    if command -v sudo >/dev/null 2>&1; then
        if [ "$interactive" = yes ]; then sudo "$@" </dev/tty; else sudo -n "$@"; fi
    elif command -v doas >/dev/null 2>&1; then
        if [ "$interactive" = yes ]; then doas "$@" </dev/tty; else doas -n "$@"; fi
    else
        return 1
    fi
}
if [ "$rules" != no ]; then
    if cmp -s "$generated_rules" "$rule" ||
        { [ ! -e "$rule" ] && cmp -s "$generated_rules" /usr/lib/udev/rules.d/70-mouse-battery.rules; }; then
        printf '%s\n' "USB receiver permissions are already installed."
        rules=no
    elif [ "$rules" = auto ] && [ "$interactive" = yes ] && command -v udevadm >/dev/null 2>&1; then
        printf '\nAllow this user session to read supported USB receivers? This asks for admin access. [y/N] '
        read -r reply </dev/tty || reply=
        case "$reply" in y|Y|yes|YES) rules=yes ;; *) rules=no ;; esac
    fi
fi
if [ "$rules" = yes ]; then
    if command -v udevadm >/dev/null 2>&1 &&
        privileged mkdir -p /etc/udev/rules.d &&
        privileged install -m 0644 "$generated_rules" "$rule" &&
        privileged udevadm control --reload-rules; then
        printf '%s\n' "USB rules installed. Reconnect the receiver or cable to apply them."
    else
        printf '%s\n' "Could not activate USB permissions. Use your distro's udev configuration or rerun with --udev." >&2
        usb_failed=yes
    fi
fi

if [ "$panel" = auto ] && [ "$interactive" = yes ]; then
    "$destination" --setup
else
    printf 'Panel setup: %s --setup\n' "$destination"
fi
case ":${PATH:-}:" in
    *":$bin_dir:"*) ;;
    *) printf '%s\n' "Add $bin_dir to PATH to use the mouse-battery command by name." ;;
esac
[ "$usb_failed" = no ]
