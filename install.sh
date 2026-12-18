#!/bin/sh
# Install AI SDLC without any AI tool. Usage: ./install.sh <project> [default|all] [extra init options]
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ $# -lt 1 ]; then
  echo "Cách dùng: $0 <project> [default|all] [tùy chọn của init]" >&2
  exit 2
fi
project=$1
shift
preset=default
case "${1:-}" in
  default|all) preset=$1; shift ;;
esac
for python in python3 python; do
  if command -v "$python" >/dev/null 2>&1 && "$python" -c 'import sys; sys.exit(sys.version_info < (3, 9))' 2>/dev/null; then
    exec "$python" "$here/scripts/sdlc.py" init "$project" --preset "$preset" "$@"
  fi
done
echo "Cần Python 3.9 trở lên." >&2
exit 2
