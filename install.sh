#!/bin/sh
# Set up AI SDLC in a project, or bring an installed one up to date. No AI tool needed. macOS and Linux.
#   ./install.sh                     asks everything, in plain language
#   ./install.sh <project>           asks how much to install
#   ./install.sh <project> all       everything, no questions; also builds aisdlc when cargo is there
#   ./install.sh <project> default   the compact set, no questions
# Any option of `sdlc.py install --help` can follow, e.g. --dry-run, --git-init, --tools skip.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
for python in python3 python; do
  if command -v "$python" >/dev/null 2>&1 && "$python" -c 'import sys; sys.exit(sys.version_info < (3, 9))' 2>/dev/null; then
    exec "$python" "$here/scripts/sdlc.py" install "$@"
  fi
done
echo "Cần Python 3.9 trở lên. Tải tại https://www.python.org/downloads/" >&2
exit 2
