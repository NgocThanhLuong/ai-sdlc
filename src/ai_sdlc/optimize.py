"""`ai-sdlc optimize`: context/token/output optimisation, memory, map and telemetry setup
(docs/design/ai-sdlc-optimize.md, ai-sdlc-codebase-cowork.md section 6)."""
import json
from pathlib import Path

from . import config, render, repomap
from .util import estimate_tokens, git, read_json, read_text, which, write_text

EXTERNAL_TOOLS = {
    'ast-grep': {'bins': ['ast-grep', 'sg'], 'license': 'MIT', 'note': 'structural code search'},
    'ccusage': {'bins': ['ccusage'], 'license': 'MIT', 'note': 'token/cost report; run with DO_NOT_TRACK=1 or --offline'},
    'repomix': {'bins': ['repomix'], 'license': 'MIT', 'note': 'context packing'},
    'rtk-oss': {'bins': ['rtk'], 'license': 'MIT (rtk-oss only; full rtk engine is BUSL-1.1)', 'note': 'command output compression'},
    'serena': {'bins': ['serena'], 'license': 'GPL-3.0-or-later', 'note': 'LSP symbol tools'},
}
EXTERNAL_SKILLS = [
    ('frontend-ui-engineering', 'addyosmani/agent-skills', 'MIT'),
    ('api-and-interface-design', 'addyosmani/agent-skills', 'MIT (read SKILL.md before pinning)'),
    ('documentation-and-adrs', 'addyosmani/agent-skills', 'MIT (read SKILL.md before pinning)'),
    ('frontend-design', 'anthropics/skills', 'Apache-2.0'),
]
BIG_DIRS = ('node_modules', 'target', 'build', 'dist', '.venv', 'venv', '.gradle', 'coverage', 'out')

COLLECTOR_CONFIG = """# OpenTelemetry Collector for ai-sdlc (local). Redaction is mandatory when prompt content is captured.
receivers:
  otlp:
    protocols:
      http:
        endpoint: 127.0.0.1:4318
processors:
  redaction:
    allow_all_keys: true
    blocked_values:
      - "(?i)(api[_-]?key|token|secret|password)\\\\s*[:=]\\\\s*\\\\S+"
      - "AKIA[0-9A-Z]{16}"
      - "gh[pousr]_[A-Za-z0-9]{36,}"
      - "sk-[A-Za-z0-9_-]{20,}"
      - "-----BEGIN [A-Z ]*PRIVATE KEY-----"
      - "xox[baprs]-[A-Za-z0-9-]{10,}"
  batch: {}
exporters:
  otlphttp:
    endpoint: http://127.0.0.1:3000/api/public/otel   # self-hosted Langfuse; change for your backend
service:
  pipelines:
    traces:
      receivers: [otlp]
      processors: [redaction, batch]
      exporters: [otlphttp]
    logs:
      receivers: [otlp]
      processors: [redaction, batch]
      exporters: [otlphttp]
"""


def always_loaded(root, tool):
    root = Path(root)
    files = ['AGENTS.md']
    if tool == 'claude' and (root / 'CLAUDE.md').is_file():
        files.append('CLAUDE.md')
    if tool == 'copilot':
        files.append('.github/copilot-instructions.md')
    if tool == 'cursor':
        for p in sorted((root / '.cursor' / 'rules').glob('*.mdc')) if (root / '.cursor' / 'rules').is_dir() else []:
            if 'alwaysApply: true' in (read_text(p, '') or ''):
                files.append(p.relative_to(root).as_posix())
    if tool == 'kiro':
        for p in sorted((root / '.kiro' / 'steering').glob('*.md')) if (root / '.kiro' / 'steering').is_dir() else []:
            text = read_text(p, '') or ''
            if 'inclusion: always' in text or not text.startswith('---'):
                files.append(p.relative_to(root).as_posix())
    return [f for f in files if (root / f).is_file()]


def measure(root, cfg):
    tokens = {}
    for tool in cfg.get('tools', []):
        tokens[tool] = sum(estimate_tokens(read_text(Path(root) / f, '')) for f in always_loaded(root, tool))
    mcp = 0
    for path, key in (('.mcp.json', 'mcpServers'), ('.cursor/mcp.json', 'mcpServers'), ('.vscode/mcp.json', 'servers'),
                      ('.kiro/settings/mcp.json', 'mcpServers')):
        data = read_json(Path(root) / path, {}) or {}
        mcp = max(mcp, len(data.get(key, {})))
    big = [d for d in BIG_DIRS if (Path(root) / d).is_dir()]
    ignored = read_text(Path(root) / '.cursorignore', '') or ''
    unignored = [d for d in big if d + '/' not in ignored and 'cursor' in cfg.get('tools', [])]
    return {'instruction_tokens': tokens, 'mcp_servers': mcp, 'big_dirs': big, 'unignored_big_dirs': unignored}


def run(instance, cfg, prompter, det=None, out=print):
    root = instance.root
    det = det or {}
    before = measure(root, cfg)
    items = []  # (group, component, status, detail)
    changed = False

    budget = cfg['optimize'].get('instruction_budget_tokens', 2000)
    over = {t: n for t, n in before['instruction_tokens'].items() if n > budget}
    items.append(('Tối ưu', 'Ngân sách chỉ dẫn (%d token)' % budget, 'Pass' if not over else 'Warn',
                  'vượt: ' + ', '.join('%s %d' % kv for kv in over.items()) if over else 'trong ngân sách'))
    items.append(('Tối ưu', 'File loại khỏi context', 'Pass', 'đã sinh theo tool (.cursorignore, deny Read của Claude)'))

    commit_map = prompter.yes('commit_map', 'Commit repo map vào repo (mặc định chỉ trên máy)?',
                              cfg['scale'].get('commit_map', False))
    if commit_map != cfg['scale'].get('commit_map', False):
        cfg['scale']['commit_map'] = commit_map
        changed = True
    try:
        data = repomap.build(root, cfg)
        items.append(('Codebase', 'Repo map', 'Pass', '%d component' % len(data['components'])))
    except Exception as exc:  # optional step: never fail init
        items.append(('Codebase', 'Repo map', 'Failed', str(exc)))

    size = det.get('size', {})
    large = (size.get('source_files', 0) >= cfg['scale']['large_repo']['files']
             or size.get('components', 1) >= cfg['scale']['large_repo']['components'])
    graph = cfg['scale']['code_graph']
    if large:
        tool = graph.get('tool') or 'codebase-memory-mcp'
        if which(tool):
            if prompter.yes('code_graph', 'Repo lớn: bật %s (MCP phạm vi project)?' % tool, False):
                graph['enabled'] = True
                changed = True
            items.append(('Công cụ ngoài', tool, 'Pass' if graph['enabled'] else 'Skipped',
                          'đã bật' if graph['enabled'] else 'người dùng từ chối'))
        else:
            items.append(('Công cụ ngoài', tool, 'Skipped', 'chưa cài; cài theo phiên bản ghim rồi chạy lại `ai-sdlc optimize`'))
    else:
        items.append(('Công cụ ngoài', graph.get('tool') or 'code graph', 'Skipped', 'repo chưa vượt ngưỡng lớn'))

    mem = cfg['memory']
    if mem.get('external') == 'projectmem':
        if which('pjm'):
            if prompter.yes('projectmem', 'Bật projectmem (nhật ký sự cố, MCP phạm vi project)?', True):
                mem['external_enabled'] = True
                changed = True
                if not (root / '.projectmem').exists():
                    result = git(root, 'rev-parse', 'HEAD')
                    from .util import run as run_cmd
                    init = run_cmd(['pjm', 'init'], root)
                    items.append(('Công cụ ngoài', 'projectmem init', 'Pass' if init.returncode == 0 else 'Failed',
                                  (init.stderr or init.stdout).strip()[:200] or 'pjm init (không --agent)'))
            items.append(('Công cụ ngoài', 'projectmem', 'Pass' if mem['external_enabled'] else 'Skipped',
                          'đã bật' if mem['external_enabled'] else 'người dùng từ chối'))
        else:
            items.append(('Công cụ ngoài', 'projectmem', 'Skipped', 'chưa cài; `pipx install projectmem==<phiên bản ghim>`'))

    for name, info in EXTERNAL_TOOLS.items():
        installed = any(which(b) for b in info['bins'])
        if not installed:
            items.append(('Công cụ ngoài', name, 'Skipped', 'chưa cài (%s)' % info['license']))
            continue
        on = prompter.yes('tool.' + name, 'Dùng %s (%s, %s)?' % (name, info['note'], info['license']), False)
        if on != cfg['optimize']['external_tools'].get(name):
            cfg['optimize']['external_tools'][name] = on
            changed = True
        items.append(('Công cụ ngoài', name, 'Pass' if on else 'Skipped', info['note'] if on else 'người dùng từ chối'))

    tel = cfg['telemetry']
    if prompter.yes('telemetry', 'Bật telemetry (OpenTelemetry → collector cục bộ → Langfuse tự host)?', tel.get('enabled', False)):
        tel['enabled'] = True
        changed = True
        write_text(instance.path('telemetry', 'otel-collector.yaml'), COLLECTOR_CONFIG)
        items.append(('Quan sát', 'Collector config', 'Pass', '.ai-sdlc/telemetry/otel-collector.yaml (có bước che credential)'))
        items.append(('Quan sát', 'Biến môi trường của tool', 'Pending human',
                      'Claude Code: CLAUDE_CODE_ENABLE_TELEMETRY=1, OTEL_LOG_USER_PROMPTS=1, '
                      'OTEL_EXPORTER_OTLP_ENDPOINT=%s (người dùng tự đặt)' % tel['otlp_endpoint']))
    else:
        items.append(('Quan sát', 'Telemetry', 'Skipped', 'tắt (mặc định)'))

    if changed:
        config.save_project(instance, cfg)
        render.apply(instance, render.render(cfg, instance))
    after = measure(root, cfg)

    lines = ['# Báo cáo tối ưu', '', '> Sinh bởi `ai-sdlc optimize`. Số token là ước lượng (khoảng 4 ký tự/token).', '',
             '## Trước và sau', '', '| Chỉ số | Trước | Sau |', '|---|---|---|']
    for tool in cfg.get('tools', []):
        lines.append('| Token chỉ dẫn luôn nạp: %s | %d | %d |' % (tool, before['instruction_tokens'].get(tool, 0),
                                                              after['instruction_tokens'].get(tool, 0)))
    lines.append('| Số MCP server | %d | %d |' % (before['mcp_servers'], after['mcp_servers']))
    lines.append('| Thư mục lớn chưa bị loại (Cursor) | %s | %s |' % (', '.join(before['unignored_big_dirs']) or '—',
                                                                     ', '.join(after['unignored_big_dirs']) or '—'))
    lines += ['', '## Việc đã làm', '', '| Nhóm | Thành phần | Trạng thái | Chi tiết |', '|---|---|---|---|']
    lines += ['| %s | %s | %s | %s |' % i for i in items]
    lines += ['', '## Skill ngoài đề xuất (SR3)', '',
              'Chỉ đưa vào bằng PR riêng sau khi người đọc hết nội dung, ghim commit SHA và sha256 '
              '(`ai-sdlc skills pin`).', '', '| Skill | Repo | License |', '|---|---|---|']
    lines += ['| %s | %s | %s |' % s for s in EXTERNAL_SKILLS]
    write_text(instance.path('reports', 'optimize.md'), '\n'.join(lines) + '\n')
    return {'items': items, 'before': before, 'after': after,
            'summary': {'items': len(items), 'failed': sum(1 for i in items if i[2] == 'Failed')}}
