"""Engine data: the shared catalog, workflows and skills. The canonical copy lives in the engine
repository's `.ai-sdlc/`; `engine_data/` inside the package is a generated bundle of it."""
from pathlib import Path
import shutil

from . import __version__
from .util import AiSdlcError, dump_json, read_json, read_text, sha256_text, write_text

PACKAGE_DIR = Path(__file__).resolve().parent
BUNDLE_DIR = PACKAGE_DIR / 'engine_data'
BUNDLED_NAMES = ('catalog.json', 'workflows.json')


def source_repo():
    """Engine repository root when running from a source checkout, else None."""
    candidate = PACKAGE_DIR.parents[1]
    if (candidate / '.ai-sdlc' / 'catalog.json').is_file() and (candidate / 'scripts' / 'sdlc.py').is_file():
        return candidate
    return None


def engine_dir():
    if (BUNDLE_DIR / 'catalog.json').is_file():
        return BUNDLE_DIR
    repo = source_repo()
    if repo:
        return repo / '.ai-sdlc'
    raise AiSdlcError('Engine data not found; reinstall ai-sdlc')


def catalog():
    return read_json(engine_dir() / 'catalog.json')


def workflows():
    return read_json(engine_dir() / 'workflows.json')


def profiles():
    return [p['id'] for p in catalog().get('profiles', [])]


def skills():
    """List of (host_name, SKILL.md text) for every engine skill."""
    result = []
    for skill in workflows().get('skills', []):
        host = skill['host_name']
        text = read_text(engine_dir() / 'skills' / host / 'SKILL.md')
        if text is not None:
            result.append((host, text))
    return result


def bundle_files(repo):
    src = Path(repo) / '.ai-sdlc'
    files = {}
    for name in BUNDLED_NAMES:
        files[name] = read_text(src / name)
    for path in sorted((src / 'skills').rglob('*')):
        if path.is_file():
            files[path.relative_to(src).as_posix()] = read_text(path)
    manifest = {'engine_version': __version__,
                'files': {rel: sha256_text(body) for rel, body in sorted(files.items())}}
    files['engine-manifest.json'] = dump_json(manifest)
    return files


def bundle(repo=None):
    repo = repo or source_repo()
    if not repo:
        raise AiSdlcError('`dev bundle` must run from the engine source repository')
    files = bundle_files(repo)
    if BUNDLE_DIR.exists():
        shutil.rmtree(BUNDLE_DIR)
    for rel, body in files.items():
        write_text(BUNDLE_DIR / rel, body)
    return len(files)


def check_bundle(repo=None, bundle_dir=None):
    repo = repo or source_repo()
    bundle_dir = Path(bundle_dir or BUNDLE_DIR)
    if not repo:
        return []
    errors = []
    expected = bundle_files(repo)
    for rel, body in expected.items():
        if read_text(bundle_dir / rel) != body:
            errors.append('Engine bundle stale or edited: ' + rel + ' (run `ai-sdlc dev bundle`)')
    if bundle_dir.exists():
        for path in bundle_dir.rglob('*'):
            if path.is_file() and path.relative_to(bundle_dir).as_posix() not in expected:
                errors.append('Unexpected file in engine bundle: ' + path.relative_to(bundle_dir).as_posix())
    return errors
