#!/usr/bin/env python3
"""Maintainer tool: rebuild vendor/harness from reviewed, extracted upstream copies. Not installed in projects.

Usage: python3 tools/vendor_harness.py <dir with claude/ codex/ copilot/ at the commits below>
Review the upstream diff before changing a commit: these files instruct agents in users' projects.
"""
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'vendor/harness'
SOURCES = {
    'claude': ('https://github.com/revfactory/harness', '3d02ed34bc0b8bbabd7d75c07a82e4dbbd8f5ef0'),
    'codex': ('https://github.com/revfactory/codex-harness', '80f8217b5b6d3f220a31f05f9c0adaf09dac40f4'),
    'copilot': ('https://github.com/drvoss/harness-100-copilot', '3636d24ef7fb43ac350ba769eece9171276b11dc')}
CHANGES = {
    'claude': ['skills/evolve renamed to harness-evolve, as the upstream README does for personal skills'],
    'codex': ['Only the skill, the five seed agents and the default config are included'],
    'copilot': [
        '27-data-pipeline: agent pipeline-reviewer renamed to data-pipeline-reviewer; 20-cicd-pipeline has a different '
        'agent with the same file name and a plain copy would overwrite one of them',
        'references/*.md moved to .github/references/ and the mentions updated',
        'Mentions of agents/<name>.md point to .github/agents/<name>.md, the edit the upstream installation guide '
        'asks users to make by hand']}


def copy(source, target, edit=None):
    for path in sorted(p for p in source.rglob('*') if p.is_file()) if source.is_dir() else [source]:
        if '__pycache__' in path.parts or path.is_symlink():
            continue
        goal = target / path.relative_to(source) if source.is_dir() else target
        if goal.exists():
            raise SystemExit('Trùng file: %s' % goal)
        goal.parent.mkdir(parents=True, exist_ok=True)
        data = path.read_bytes().replace(b'\r\n', b'\n')
        goal.write_bytes(edit(data.decode('utf-8')).encode('utf-8') if edit else data)


def main(root):
    if OUT.exists():
        shutil.rmtree(str(OUT))
    up = root / 'claude'
    copy(up / 'LICENSE', OUT / 'claude/LICENSE')
    copy(up / 'skills/harness', OUT / 'claude/harness')
    copy(up / 'skills/evolve', OUT / 'claude/harness-evolve', lambda t: t.replace('name: evolve\n', 'name: harness-evolve\n', 1))
    up = root / 'codex'
    for name in ('LICENSE', 'NOTICE'):
        copy(up / name, OUT / 'codex' / name)
    copy(up / 'skills/harness', OUT / 'codex/harness')
    copy(up / '.codex/agents', OUT / 'codex/agents')
    copy(up / '.codex/config.toml', OUT / 'codex/config.toml')
    up = root / 'copilot'
    for name in ('LICENSE', 'ATTRIBUTION.md'):
        copy(up / name, OUT / 'copilot' / name)
    copy(up / 'skills/harness-generator', OUT / 'copilot/harness-generator')
    copy(up / 'references', OUT / 'copilot/references')
    for folder in sorted((up / 'harnesses').iterdir()):
        def edit(text, name=folder.name):
            if name == '27-data-pipeline':
                text = text.replace('pipeline-reviewer', 'data-pipeline-reviewer')
            return re.sub(r'(?<![\w/.-])(agents|references|skills)/([a-z0-9-]+(/SKILL)?\.md)', r'.github/\1/\2', text)
        for agent in sorted((folder / 'agents').glob('*.md')):
            name = agent.name.replace('pipeline-reviewer', 'data-pipeline-reviewer') if folder.name == '27-data-pipeline' else agent.name
            copy(agent, OUT / 'copilot/agents' / name, edit)
        for skill in sorted(p for p in (folder / 'skills').iterdir() if p.is_dir()):
            copy(skill, OUT / 'copilot/skills' / skill.name, edit)
        copy(folder / 'HARNESS.md', OUT / 'copilot/docs' / (folder.name + '.md'), edit)
    files = {p.relative_to(OUT).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
             for p in sorted(OUT.rglob('*')) if p.is_file()}
    (OUT / 'PROVENANCE.json').write_text(json.dumps({
        'schema_version': '1.0', 'license': 'Apache-2.0',
        'sources': {k: {'repository': r, 'commit': c, 'changes': CHANGES[k]} for k, (r, c) in SOURCES.items()},
        'files': files}, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print('%d file' % len(files))


if __name__ == '__main__':
    main(Path(sys.argv[1]).resolve())
