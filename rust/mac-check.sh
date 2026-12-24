#!/bin/sh
# Type-check the Mac and Windows targets inside Linux: no SDK and no linking.
# A real run needs that machine: see ../mac-test.sh.
set -eu
here=$(cd "$(dirname "$0")" && (pwd -W 2>/dev/null || pwd))
MSYS_NO_PATHCONV=1 docker run --rm -v "$here:/src:ro" -w /src \
  -v aisdlc-cargo:/usr/local/cargo/registry -v aisdlc-target:/tmp/target -e CARGO_TARGET_DIR=/tmp/target \
  "${AISDLC_RUST_IMAGE:-rust:1-bookworm}" sh -c '
    targets="aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc"
    rustup target add $targets >/dev/null 2>&1
    for t in $targets; do
      echo "== $t"
      cargo check --bins --no-default-features --target "$t" || exit 1
    done'
