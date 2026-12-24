#!/bin/sh
# Run on a Mac, from a clone of this repo: sh mac-test.sh
# Needs Python 3.9+, git and the Rust toolchain (https://rustup.rs). Writes mac-test.log.
set -u
cd "$(dirname "$0")" || exit 1
AISDLC_REPO=$PWD
export AISDLC_REPO  # without it the MCP tests skip
{
  sw_vers 2>/dev/null; uname -m; python3 --version; cargo --version
  echo "== python"; python3 -m unittest discover -s tests; echo "python exit $?"
  echo "== rust"; (cd rust && cargo test --no-fail-fast); echo "rust exit $?"
  if [ "$(uname -s)" = Darwin ]; then
    echo "== keychain (adds one test item 'aisdlc-vault' to your login keychain)"
    (cd rust && cargo test keychain_keeps -- --ignored); echo "keychain exit $?"
  fi
} 2>&1 | tee mac-test.log
