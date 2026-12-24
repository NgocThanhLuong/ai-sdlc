#!/bin/sh
# Gives one small task to one real worker on a throwaway project and shows what came of it.
# Usage: sh tools-test.sh claude|codex|grok|fake     (writes tools-test.log)
# Needs Python 3.9+, git, the Rust toolchain (or AISDLC_BIN) and the tool itself, logged in.
# It costs money on your account. Docker is optional: without it no test evidence is recorded.
# Nothing of your own setup is touched: the hub key and database live in a new temporary folder.
set -u
tool=${1:-}
case "$tool" in claude | codex | grok | fake) ;; *) echo "usage: sh tools-test.sh claude|codex|grok|fake" >&2; exit 2 ;; esac
repo=$(cd "$(dirname "$0")" && pwd)
py=$(command -v python3 || command -v python)

run() {
  set -e
  bin=${AISDLC_BIN:-}
  if [ -z "$bin" ]; then
    (cd "$repo/rust" && cargo build --release)
    bin=$repo/rust/target/release/aisdlc
  fi
  tmp=$(mktemp -d)
  export AISDLC_HOME="$tmp/home"
  mkdir -p "$tmp/shop/src" "$tmp/shop/tests" "$tmp/shop/.ai-sdlc"
  cd "$tmp/shop"
  git init -q
  printf 'def add(a, b):\n    return a + b\n' > src/calc.py
  printf 'import sys\nimport unittest\n\nsys.path.insert(0, "src")\nfrom calc import add\n\n\nclass AddTest(unittest.TestCase):\n    def test_add(self):\n        self.assertEqual(add(1, 2), 3)\n' > tests/test_calc.py
  printf '.ai-sdlc/\n__pycache__/\n' > .gitignore
  git add -A
  git -c user.name=t -c user.email=t@example.invalid commit -qm base
  git config user.name "ai-sdlc test"
  git config user.email test@example.invalid
  command_line=
  [ "$tool" = fake ] && command_line=",\"commands\":{\"fake\":[\"$py\",\"$repo/rust/verify/fake_worker.py\",\"{mcp_config}\",\"{task}\"]}"
  # "none" comes first and has no command, so no leader is started: only the worker is tried
  cat > .ai-sdlc/project.json <<JSON
{"agents":{"tools":["none","$tool"],"schedule":{"workdays":["mon","tue","wed","thu","fri","sat","sun"],"hours":"00:00-23:59"}$command_line},
 "commands":{"unit":"python -m unittest discover -s tests"},"sandbox":{"image":"python:3.13-slim"}}
JSON
  cat > "$tmp/plan.json" <<'JSON'
{"tasks":[{"id":"A","req":"REQ-1","title":"Add mul(a, b), which returns a times b, to src/calc.py, with a unit test","paths":["src","tests"],"budget_minutes":10}]}
JSON
  "$bin" agents plan import "$tmp/plan.json"
  "$bin" agents task approve A
  "$bin" agents task assign A implementer "$tool"
  "$bin" agents run > "$tmp/supervisor.log" 2>&1 &
  supervisor=$!
  trap 'kill $supervisor 2>/dev/null || true' EXIT
  status=Assigned
  n=0
  while [ $n -lt 144 ]; do
    sleep 5
    n=$((n + 1))
    status=$("$bin" agents task list | awk '$1 == "A" { print $2 }')
    case "$status" in Assigned | Claimed) ;; *) break ;; esac
  done
  # the supervisor ends a worker that is still running before it is ended itself
  "$bin" agents stop > /dev/null
  sleep 3
  kill $supervisor 2>/dev/null || true
  set +e
  echo "== task"; "$bin" agents task show A
  branch=$(git for-each-ref --format='%(refname:short)' refs/heads/feature | head -n 1)
  echo "== commits on $branch"; git log --stat --oneline "HEAD..$branch"
  echo "== worker log (last 60 lines)"; tail -n 60 .ai-sdlc/runs/A/worker.log
  echo "== supervisor"; cat "$tmp/supervisor.log"
  echo "== folder kept for a look: $tmp"
  if [ "$status" = InReview ] && [ -n "$(git log --oneline "HEAD..$branch")" ]; then
    echo "RESULT: PASS ($tool did the task and handed it in)"
  else
    echo "RESULT: FAIL (task is $status)"
  fi
}

log=${TOOLS_TEST_LOG:-$repo/tools-test.log}
{
  echo "$tool on $(uname -s) $(uname -m); $($py --version 2>&1)"
  run
} 2>&1 | tee "$log"
grep -q "^RESULT: PASS" "$log"
