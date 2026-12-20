#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
umask 022
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
[ -n "$version" ] || exit 1
if [ "$#" -gt 0 ] && [ "$1" != "v$version" ]; then
    printf 'Release tag %s must match Cargo.toml (v%s).\n' "$1" "$version" >&2
    exit 1
fi
out=target/distribution
target_dir=${CARGO_TARGET_DIR:-target}
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
trap 'exit 1' HUP INT TERM
install -m 0644 LICENSE 70-mouse-battery.rules "$stage"

for arch in x86_64 aarch64; do
    case "$arch" in x86_64) deb_arch=amd64 ;; aarch64) deb_arch=arm64 ;; esac
    target="$arch-unknown-linux-musl"
    RUSTFLAGS="${RUSTFLAGS:-} -C linker=rust-lld" cargo build --release --locked --target "$target" --target-dir "$target_dir"
    binary="$target_dir/$target/release/mouse-battery"

    install -m 0755 "$binary" "$stage/mouse-battery"
    tar -czf "$out/mouse-battery-$arch-linux.tar.gz" -C "$stage" mouse-battery LICENSE 70-mouse-battery.rules

    deb="$stage/$deb_arch"
    install -Dm755 "$binary" "$deb/usr/bin/mouse-battery"
    install -Dm644 70-mouse-battery.rules "$deb/usr/lib/udev/rules.d/70-mouse-battery.rules"
    install -Dm644 LICENSE "$deb/usr/share/doc/mouse-battery/copyright"
    mkdir -p "$deb/DEBIAN"
    cat > "$deb/DEBIAN/control" <<CONTROL
Package: mouse-battery
Version: $version
Section: utils
Priority: optional
Architecture: $deb_arch
Maintainer: Mouse Battery contributors <Yarous@users.noreply.github.com>
Homepage: https://github.com/Yarous/mouse_battery
Recommends: udev
Description: Wireless mouse battery indicator for Linux
 Show battery charge in a desktop tray, Waybar or another status bar.
CONTROL
    cat > "$deb/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if [ "$1" = configure ] && command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules 2>/dev/null || :
fi
POSTINST
    cat > "$deb/DEBIAN/postrm" <<'POSTRM'
#!/bin/sh
set -e
if [ "$1" = remove ] && command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules 2>/dev/null || :
fi
POSTRM
    chmod 0755 "$deb/DEBIAN/postinst" "$deb/DEBIAN/postrm"
    dpkg-deb --root-owner-group --build "$deb" "$out/mouse-battery_${version}_${deb_arch}.deb"
done

install -m 0755 install.sh "$out/install.sh"
(cd "$out" && sha256sum mouse-battery-x86_64-linux.tar.gz mouse-battery-aarch64-linux.tar.gz "mouse-battery_${version}_amd64.deb" "mouse-battery_${version}_arm64.deb" install.sh > SHA256SUMS)
printf 'Release files are in %s\n' "$out"
