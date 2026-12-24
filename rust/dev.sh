#!/bin/sh
# Build and test inside a pinned Rust image; nothing is built on the host.
# Usage: sh dev.sh [cargo args...]   (default: test)
# Cache lives in the docker volumes aisdlc-cargo and aisdlc-target.
IMAGE=${AISDLC_RUST_IMAGE:-rust:1-bookworm}
[ $# -eq 0 ] && set -- test
MSYS_NO_PATHCONV=1 docker run --rm \
  -v "$(cd "$(dirname "$0")" && pwd -W 2>/dev/null || pwd):/src" -w /src \
  -v "$(cd "$(dirname "$0")/.." && pwd -W 2>/dev/null || pwd):/repo:ro" -e AISDLC_REPO=/repo \
  -v aisdlc-cargo:/usr/local/cargo/registry -v aisdlc-target:/tmp/target \
  -e CARGO_TARGET_DIR=/tmp/target "$IMAGE" \
  sh -c 'rustup component add clippy >/dev/null 2>&1; cargo "$@"' sh "$@"
