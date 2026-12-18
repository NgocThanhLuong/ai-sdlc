#!/bin/sh
# Install AI SDLC without any AI tool.
#   ./install.sh                     asks everything, in plain language
#   ./install.sh <project>           asks how much to install
#   ./install.sh <project> all       installs everything, no questions
#   ./install.sh <project> default   installs the compact set, no questions
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
for python in python3 python; do
  if command -v "$python" >/dev/null 2>&1 && "$python" -c 'import sys; sys.exit(sys.version_info < (3, 9))' 2>/dev/null; then
    if [ $# -eq 0 ]; then
      [ -t 0 ] || { echo "Cách dùng: $0 <project> [all|default] [tùy chọn của init]" >&2; exit 2; }
      exec "$python" "$here/scripts/sdlc.py" init
    fi
    project=$1
    shift
    case "${1:-}" in
      default|all) preset=$1; shift ;;
      *) if [ -t 0 ]; then preset=; else preset=default; fi ;;
    esac
    exec "$python" "$here/scripts/sdlc.py" init "$project" ${preset:+--preset "$preset"} "$@"
  fi
done
echo "Cần Python 3.9 trở lên. Tải tại https://www.python.org/downloads/" >&2
exit 2
