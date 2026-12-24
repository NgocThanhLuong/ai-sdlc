"""Import first in a test module that runs the installer: the machine's own Rust and aisdlc must never be
found or run by a test. Without this, `upgrade` sees an older aisdlc and builds it for real."""
import os
from pathlib import Path
import shutil

ROOT = Path(__file__).resolve().parents[1]
os.environ['CARGO_HOME'] = str(ROOT / 'no-cargo-here')
_all = os.environ['PATH'].split(os.pathsep)
_keep = [p for p in _all if not any((Path(p) / (n + e)).exists() for n in ('cargo', 'aisdlc') for e in ('', '.exe', '.cmd'))]
for _need in ('git', 'sh'):  # in case one of them shares a folder with the Rust of the machine
    _found = shutil.which(_need)
    if _found and not shutil.which(_need, path=os.pathsep.join(_keep)):
        _keep.append(str(Path(_found).parent))
os.environ['PATH'] = os.pathsep.join(_keep)
os.environ.pop('AISDLC_BIN', None)
