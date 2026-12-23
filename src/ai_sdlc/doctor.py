"""`ai-sdlc doctor` and the install report (install doc 5.5, 5.7)."""
from pathlib import Path
import shlex

from . import __version__, config, engine, render, repomap
from .util import estimate_tokens, git_out, read_json, read_text, sha256_file, which, write_text

PASS, WARN, SKIP, HUMAN, FAIL = 'Pass', 'Warn', 'Skipped', 'Pending human', 'Failed'


def _first_token(command):
    try:
        parts = shlex.split(command)
    except ValueError:
        return None
    for part in parts:
        if part in ('cd', '&&') or '=' in part.split('/')[0]:
            continue
        return part
    return None


def checks(instance, cfg):
    root = instance.root
    out = []
    add = lambda group, comp, status, detail='': out.append((group, comp, status, detail))
    errors, warnings = config.validate_project(cfg, engine.profiles())
    add('Lõi', 'project.json', FAIL if errors else PASS, '; '.join(errors) or 'đúng schema 2.0')
    for w in warnings:
        add('Quyền và duyệt', 'Người duyệt', HUMAN if not config.is_configured(cfg) else FAIL, w)
    if not warnings:
        add('Quyền và duyệt', 'Người duyệt', PASS, 'đủ cho 5 cổng')
    pinned = cfg.get('ai_sdlc_version')
    add('Lõi', 'Phiên bản CLI', PASS if pinned == __version__ else WARN,
        'CLI %s, project ghim %s' % (__version__, pinned))
    if errors:
        return out
    man = render.manifest_errors(instance, cfg)
    stale = render.stale_errors(instance, cfg)
    add('Lõi', 'File managed khớp manifest', FAIL if man else PASS, '; '.join(man[:5]) + (' …' if len(man) > 5 else ''))
    add('Chỉ dẫn và adapter', 'Adapter theo tools (%s)' % ', '.join(cfg.get('tools', [])), FAIL if stale else PASS,
        '; '.join(stale[:5]) + (' …' if len(stale) > 5 else ''))
    notes = render.unverified_notes(render.render(cfg, instance))
    if notes:
        add('Chỉ dẫn và adapter', 'Cần kiểm khi dùng lần đầu', WARN, '; '.join(notes))
    for rel in ('.gitignore', '.gitattributes'):
        add('Lõi', rel, PASS if '# ai-sdlc:begin' in (read_text(root / rel, '') or '') else FAIL)
    from .install import hooks_installed
    add('Chặn', 'Git hook trên máy này', PASS if hooks_installed(root) else WARN,
        '' if hooks_installed(root) else 'chạy `ai-sdlc hooks install`')
    if cfg.get('ci', {}).get('provider') == 'github':
        wf = read_text(root / '.github/workflows/ai-sdlc.yml')
        spec = cfg.get('ci', {}).get('install_spec') or ('ai-sdlc==' + str(pinned))
        add('Chặn', 'CI workflow', PASS if wf and spec in wf and 'ai-sdlc ci' in wf else FAIL,
            '' if wf and spec in wf else ('thiếu .github/workflows/ai-sdlc.yml' if not wf
                                          else 'workflow không cài đúng `%s`; chạy `ai-sdlc sync`' % spec))
        add('Chặn', 'Workflow theo lịch', PASS if (root / '.github/workflows/ai-sdlc-scheduled.yml').is_file() else FAIL)
        co = read_text(root / '.github/CODEOWNERS', '') or ''
        covered = all(p in co for p in ('/.ai-sdlc/approvals/', '/.ai-sdlc/locks/', '/.ai-sdlc/project.json'))
        placeholder = '@REPLACE-WITH-APPROVERS' in co
        add('Chặn', 'CODEOWNERS', FAIL if not covered else (HUMAN if placeholder else PASS),
            'khai approvers rồi `ai-sdlc sync`' if placeholder else '')
        add('Quyền và duyệt', 'Branch protection', *branch_protection(root))
    else:
        add('Chặn', 'CI', SKIP, 'CI ngoài GitHub để sau (I3); dùng `ai-sdlc ci` trong pipeline của bạn')
    budget = cfg.get('optimize', {}).get('instruction_budget_tokens', 2000)
    from .optimize import measure
    m = measure(root, cfg)
    over = {t: n for t, n in m['instruction_tokens'].items() if n > budget}
    add('Tối ưu', 'Ngân sách chỉ dẫn', WARN if over else PASS,
        ', '.join('%s %d token' % kv for kv in over.items()) or 'trong %d token' % budget)
    if m['unignored_big_dirs']:
        add('Tối ưu', 'Thư mục lớn chưa bị loại', WARN, ', '.join(m['unignored_big_dirs']))
    for key, command in sorted(cfg.get('commands', {}).items()):
        if command:
            prog = _first_token(command)
            local = prog and (root / prog).exists()
            add('Lõi', 'Lệnh %s' % key, PASS if (prog and (which(prog) or local)) else WARN,
                '`%s`' % command + ('' if prog and (which(prog) or local) else ' — chương trình không có trên máy'))
    out.extend(secret_checks(instance, cfg))
    scanner = cfg.get('secret_scan', {}).get('scanner')
    add('Kiểm tra chất lượng', 'Scanner secret (%s)' % scanner, PASS if scanner and which(scanner) else WARN,
        '' if scanner and which(scanner) else 'chưa cài; dùng mẫu dự phòng của ai-sdlc')
    cov = cfg.get('coverage', {})
    add('Kiểm tra chất lượng', 'Coverage', PASS if cov.get('report') and cov.get('format') else WARN,
        '%s (%s)' % (cov.get('report'), cov.get('format')) if cov.get('report') else 'chưa khai báo coverage.report/format')
    state = repomap.status(root, cfg)
    if state != 'fresh':
        if cfg.get('scale', {}).get('commit_map'):
            add('Codebase', 'Repo map', FAIL, 'map đã commit nhưng %s; chạy `ai-sdlc map`' % state)
        else:
            repomap.build(root, cfg)
            add('Codebase', 'Repo map', PASS, 'tự sinh lại (map chỉ trên máy)')
    else:
        add('Codebase', 'Repo map', PASS, 'mới')
    index = read_text(instance.path('memory', 'INDEX.md'))
    add('Codebase', 'memory/INDEX.md', FAIL if index is None else (WARN if estimate_tokens(index) > 1500 else PASS))
    for name, on in cfg.get('optimize', {}).get('external_tools', {}).items():
        if on:
            from .optimize import EXTERNAL_TOOLS
            ok = any(which(b) for b in EXTERNAL_TOOLS.get(name, {}).get('bins', [name]))
            add('Công cụ ngoài', name, PASS if ok else FAIL, '' if ok else 'được bật nhưng không có trên máy')
    for name, server in render.mcp_servers(cfg).items():
        ok = which(server['command'])
        add('Công cụ ngoài', 'MCP %s (phạm vi project)' % name, PASS if ok else FAIL,
            '' if ok else 'lệnh `%s` không có trên máy' % server['command'])
    if cfg.get('memory', {}).get('external_enabled') and git_out(root, 'config', '--get', 'core.hooksPath') == '.ai-sdlc/hooks':
        if (root / '.git' / 'hooks').is_dir() and any(p.name != 'pre-commit.sample' and not p.name.endswith('.sample')
                                                      for p in (root / '.git' / 'hooks').iterdir()):
            add('Công cụ ngoài', 'Hook của projectmem', WARN,
                'core.hooksPath=.ai-sdlc/hooks bỏ qua .git/hooks; dùng pre-commit/husky/lefthook để ghép hook')
    tel = cfg.get('telemetry', {})
    if tel.get('enabled'):
        col = read_text(instance.path('telemetry', 'otel-collector.yaml'), '') or ''
        if tel.get('capture_prompt_content') and 'redaction' not in col:
            add('Quan sát', 'Che credential ở collector', FAIL, 'capture_prompt_content bật mà collector không có bước che (OPT-11)')
        else:
            add('Quan sát', 'Collector', PASS)
    if cfg.get('agents', {}).get('cross_tool_review') and len(cfg.get('tools', [])) < 2:
        add('Chỉ dẫn và adapter', 'Review chéo tool', WARN, 'chỉ có một tool; review cùng tool, context riêng (L2)')
    from .skills import external_skill_errors
    ext = external_skill_errors(instance, cfg)
    if cfg.get('external_skills'):
        add('Chỉ dẫn và adapter', 'Skill ngoài đã ghim', FAIL if ext else PASS, '; '.join(ext))
    bundle = engine.check_bundle()
    if bundle:
        add('Lõi', 'Engine bundle', FAIL, '; '.join(bundle[:3]))
    return out


def secret_checks(instance, cfg):
    from .secrets import validate_secrets
    out = []
    data = read_json(instance.secrets_file, {'secrets': []}) or {'secrets': []}
    errors, warnings = validate_secrets(data)
    entries = data.get('secrets', [])
    out.append(('Credential', 'secrets.json', 'Failed' if errors else ('Warn' if warnings else 'Pass'),
                '; '.join(errors + warnings) or '%d tham chiếu' % len(entries)))
    sops_entries = [e for e in entries if e.get('backend') == 'sops']
    has_cfg = (instance.root / '.sops.yaml').is_file()
    tools_ok = bool(which('sops') and which('age'))
    if sops_entries:
        out.append(('Credential', 'sops + age', 'Pass' if tools_ok and has_cfg else 'Failed',
                    '' if tools_ok and has_cfg else 'cần sops, age và .sops.yaml'))
    else:
        out.append(('Credential', '.sops.yaml', 'Pass' if has_cfg else 'Pending human',
                    '' if has_cfg else 'mỗi người tự chạy age-keygen rồi thêm khóa công khai'))
    return out


def branch_protection(root):
    if not which('gh'):
        return HUMAN, 'không có `gh` để đọc; bật required check `ai-sdlc` và review CODEOWNERS (người admin làm)'
    branch = git_out(root, 'symbolic-ref', '--short', 'refs/remotes/origin/HEAD').split('/')[-1] or 'main'
    from .util import run
    result = run(['gh', 'api', 'repos/{owner}/{repo}/branches/%s/protection' % branch], root)
    if result.returncode != 0:
        return HUMAN, 'chưa bật hoặc không có quyền đọc branch protection của %s' % branch
    text = result.stdout
    ok = 'ai-sdlc' in text and 'require_code_owner_reviews": true' in text.replace(' ', '').replace('":true', '": true')
    return (PASS, '') if ok else (HUMAN, 'thiếu required check ai-sdlc hoặc review CODEOWNERS')


def install_report(instance, cfg, det, actions, opt):
    rows = list(checks(instance, cfg))
    rows += [r for r in opt.get('items', []) if not any(r[1] == x[1] for x in rows)]
    if det.get('has_code'):
        rows.append(('Khảo sát', 'survey/*.md', PASS if instance.path('survey', 'stack.md').is_file() else FAIL, ''))
    rows.append(('Lõi', 'File sinh ra', PASS, '%d tạo/cập nhật, %d giữ nguyên' % (
        sum(1 for a in actions if a[1] in ('create', 'update', 'overwrite-edited')),
        sum(1 for a in actions if a[1] in ('unchanged', 'kept')))))
    rows.append(('Quyền và duyệt', 'PR cài đặt', HUMAN, 'mở PR từ nhánh cài đặt; người có quyền admin duyệt (mục 8)'))
    failed = sum(1 for r in rows if r[2] == FAIL)
    return {'rows': rows, 'failed': failed, 'status': cfg.get('status'), 'version': __version__}


def format_report(report):
    lines = ['ai-sdlc %s — báo cáo cài đặt (trạng thái %s)' % (report['version'], report['status'])]
    width = max(len(r[1]) for r in report['rows'])
    for group, comp, status, detail in report['rows']:
        lines.append('  %-14s %-*s %-14s %s' % (status, width, comp, '[' + group + ']', detail or ''))
    lines.append('Kết quả: %s' % ('THÀNH CÔNG (không có Failed)' if report['failed'] == 0
                                  else 'CÓ %d MỤC FAILED — sửa rồi chạy lại `ai-sdlc init`' % report['failed']))
    return '\n'.join(lines)


def write_install_report(instance, report):
    lines = ['# Báo cáo cài đặt ai-sdlc', '',
             '> Sinh bởi `ai-sdlc init`/`doctor`. Thành công khi không có Failed và phần bắt buộc là Pass hoặc Pending human.', '',
             '- Phiên bản: %s' % report['version'], '- Trạng thái project: %s' % report['status'],
             '- Failed: %d' % report['failed'], '', '| Nhóm | Thành phần | Trạng thái | Chi tiết |', '|---|---|---|---|']
    for group, comp, status, detail in report['rows']:
        lines.append('| %s | %s | %s | %s |' % (group, comp, status, (detail or '').replace('|', '\\|')))
    write_text(instance.path('reports', 'install.md'), '\n'.join(lines) + '\n')


def doctor(instance, cfg, out=print):
    rows = checks(instance, cfg)
    report = {'rows': rows, 'failed': sum(1 for r in rows if r[2] == FAIL), 'status': cfg.get('status'),
              'version': __version__}
    out(format_report(report))
    return 1 if report['failed'] else 0
