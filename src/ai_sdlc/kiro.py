"""`ai-sdlc import-kiro`: Kiro specs are drafts; `.ai-sdlc/specs/` is the source of truth (Q2, option A)."""
from . import sdd
from .util import AiSdlcError, read_text, write_text

DRAFT = '> Nhập từ Kiro `%s` (bản nháp). Chưa có giá trị duyệt; đi qua các cổng SDD như spec khác.\n\n'


def import_spec(instance, name, req=None):
    src = instance.root / '.kiro' / 'specs' / name
    if not src.is_dir():
        raise AiSdlcError('No Kiro spec at .kiro/specs/%s' % name)
    req = req or sdd.next_req_id(instance)
    dest = sdd.spec_dir(instance, req)
    if dest.exists() and any(dest.iterdir()):
        raise AiSdlcError('%s already exists' % req)
    written = []
    for kiro_name, ours in (('requirements.md', 'spec.md'), ('design.md', 'plan.md'), ('tasks.md', 'tasks.md')):
        text = read_text(src / kiro_name)
        if text is None:
            continue
        header = '# %s: %s\n\n' % (req, name) if ours == 'spec.md' else '# %s: %s\n\n' % (req, ours[:-3])
        body = text
        if ours == 'spec.md':
            body = convert_requirements(text)
        if ours == 'tasks.md':
            body = convert_tasks(text)
        write_text(dest / ours, header + DRAFT % ('.kiro/specs/%s/%s' % (name, kiro_name)) + body)
        written.append(ours)
    if not written:
        raise AiSdlcError('Kiro spec %s has none of requirements.md, design.md, tasks.md' % name)
    return req, written


def convert_requirements(text):
    """Number Kiro EARS acceptance criteria as AC-xx so the matrix can track them; keep the original."""
    lines, n = [], 0
    for line in text.splitlines():
        stripped = line.strip()
        if stripped[:2] in ('1.', '2.', '3.', '4.', '5.', '6.', '7.', '8.', '9.') or \
                any(stripped.upper().startswith(k) for k in ('WHEN ', 'IF ', 'WHILE ', 'WHERE ', 'THE ')):
            if 'SHALL' in stripped.upper():
                n += 1
                lines.append('- AC-%02d: %s' % (n, stripped.lstrip('0123456789. ')))
                continue
        lines.append(line)
    out = '\n'.join(lines)
    if '## Câu hỏi mở' not in out:
        out += '\n\n## Câu hỏi mở\n\n- Kiểm tra lại các AC đã nhập từ Kiro\n'
    return out


def convert_tasks(text):
    out, n = [], 0
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith(('- [ ]', '- [x]', '- [X]')):
            n += 1
            out.append('### T-%d: %s\n\nScope: <đường dẫn>\nAC: \n' % (n, stripped[5:].strip().lstrip('0123456789. ')))
        else:
            out.append(line)
    return '\n'.join(out)
