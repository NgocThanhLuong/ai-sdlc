#!/bin/sh
# RS1: copy every crate (~110 MB, 69 crates) into the docker volume aisdlc-vendor and prove the build works from
# that copy alone, with no network. `--locked` makes cargo refuse anything that differs from Cargo.lock, and cargo
# checks each crate against the checksum pinned there. The copy stays in the volume: writing 110 MB of small files
# through a Windows bind mount takes minutes. `sh vendor.sh --export` copies it to rust/vendor (gitignored) for a
# person who decides to commit it.
# Usage: sh vendor.sh [--export]
set -e
IMAGE=${AISDLC_RUST_IMAGE:-rust:1-bookworm}
HERE="$(cd "$(dirname "$0")" && pwd -W 2>/dev/null || pwd)"
run() { MSYS_NO_PATHCONV=1 docker run --rm "$@"; }
if [ "$1" = "--export" ]; then
  rm -rf vendor && mkdir vendor
  run -v aisdlc-vendor:/vendor:ro -v "$HERE/vendor:/out" "$IMAGE" sh -c 'cp -r /vendor/. /out/'
  echo "exported to rust/vendor ($(ls vendor | wc -l) crates)"; exit 0
fi
run -v aisdlc-vendor:/vendor "$IMAGE" sh -c 'rm -rf /vendor/* /vendor/.[!.]* 2>/dev/null; true'
run -v "$HERE/Cargo.toml:/src/Cargo.toml:ro" -v "$HERE/Cargo.lock:/src/Cargo.lock:ro" -v "$HERE/src:/src/src:ro" -v aisdlc-vendor:/vendor \
  -v aisdlc-cargo:/usr/local/cargo/registry -w /src "$IMAGE" cargo vendor --locked /vendor >/dev/null
echo "vendored $(run -v aisdlc-vendor:/vendor:ro "$IMAGE" ls /vendor | wc -l) crates"
run --network none -v "$HERE:/src" -w /src -v aisdlc-vendor:/vendor:ro -v aisdlc-target:/tmp/target -e CARGO_TARGET_DIR=/tmp/target "$IMAGE" \
  cargo build --bins --locked --offline \
  --config 'source.crates-io.replace-with="vendored-sources"' \
  --config 'source.vendored-sources.directory="/vendor"'
echo "offline build from the vendored copy: OK"
