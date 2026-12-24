#!/bin/sh
# Checks of aisdlc against real software, all inside Docker. Usage: sh verify.sh otlp-mail|fastapi|spring|worker
set -eu
here=$(cd "$(dirname "$0")" && (pwd -W 2>/dev/null || pwd))
sh "$(dirname "$0")/dev.sh" build >/dev/null
run() { MSYS_NO_PATHCONV=1 docker run --rm -v "$here/verify:/verify:ro" -v aisdlc-target:/tmp/target "$@"; }
case "${1:-}" in
  otlp-mail)
    run python:3.12-bookworm sh -c 'pip install -q opentelemetry-sdk opentelemetry-exporter-otlp-proto-http && python /verify/otlp_mail.py' ;;
  fastapi)
    run -v "$here/..:/repo:ro" python:3.12-bookworm sh /verify/stacks.sh fastapi ;;
  spring)
    docker build -q -t aisdlc-verify-spring -f "$here/verify/spring.Dockerfile" "$here/verify" >/dev/null
    run -v "$here/..:/repo:ro" aisdlc-verify-spring sh /verify/stacks.sh spring ;;
  worker)
    run -v "$here/..:/repo:ro" -e AISDLC_BIN=/tmp/target/debug/aisdlc -e TOOLS_TEST_LOG=/tmp/tools.log python:3.12-bookworm sh /repo/tools-test.sh fake ;;
  *) echo "usage: sh verify.sh otlp-mail|fastapi|spring|worker" >&2; exit 2 ;;
esac
