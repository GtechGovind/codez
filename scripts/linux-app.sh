#!/bin/bash
# Builds the Linux app in a container, also on a Mac: target/linux/Codez-<version>-linux-x86_64.deb and .tar.gz.
# It needs Docker. The first build takes a while. With TEST=1 it runs clippy and the tests first.
# CODEZ_CARGO and CODEZ_TARGET can name folders to use in place of the Docker volumes, such as for a CI cache.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ "${1:-}" != --in-container ]; then
    docker build --tag codez-linux --file scripts/linux.Dockerfile scripts
    exec docker run --rm --volume "$PWD:/codez" --volume "${CODEZ_CARGO:-codez-cargo}:/cargo" --volume "${CODEZ_TARGET:-codez-target}:/target" \
        --env CARGO_HOME=/cargo --env CARGO_TARGET_DIR=/target --env TEST --workdir /codez \
        codez-linux scripts/linux-app.sh --in-container
fi

if [ -n "${TEST:-}" ]; then
    # The Linux-only code is linted only here.
    cargo clippy --locked --workspace --all-targets -- -D warnings
    # Not in release: GPUI's debug selectors, which the window tests look for, need debug assertions.
    cargo test --locked --workspace --no-fail-fast
fi
cargo build --locked --release --package codez-app --bin codez
version=$(sed -n 's/^version = "\(.*\)"/\1/p' frontend/Cargo.toml | head -1)
name="Codez-$version-linux-x86_64"
out=target/linux
mkdir -p "$out"

root=$(mktemp -d)
install -D /target/x86_64-unknown-linux-gnu/release/codez "$root/usr/bin/codez"
x86_64-linux-gnu-strip "$root/usr/bin/codez"
install -Dm644 frontend/assets/icons/Codez.png "$root/usr/share/icons/hicolor/512x512/apps/codez.png"
install -Dm644 scripts/codez.desktop "$root/usr/share/applications/codez.desktop"
install -Dm644 LICENSE "$root/usr/share/doc/codez/copyright"
tar --create --gzip --file "$out/$name.tar.gz" --owner 0 --group 0 --transform "s|^\./usr|Codez|" --directory "$root" ./usr

mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: codez
Version: $version
Architecture: amd64
Maintainer: Govind Yadav <43997191+GtechGovind@users.noreply.github.com>
Section: devel
Priority: optional
Homepage: https://github.com/GtechGovind/codez
Depends: bash, ca-certificates, libc6 (>= 2.35), libxkbcommon0, libxkbcommon-x11-0, libfontconfig1, libvulkan1
Recommends: git, gnome-keyring | kwalletmanager, mesa-vulkan-drivers
Description: Desktop coding agent
 Give it a task and a project folder. It works with bash until the task is done.
CONTROL
dpkg-deb -Zxz --root-owner-group --build "$root" "$out/$name.deb"
ls -l "$out"
