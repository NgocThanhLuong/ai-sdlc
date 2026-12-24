"""What to do next, chosen from the state of the project and from what the person just asked.

`sdlc.py tips` prints the suggestions that fit right now, `tips --all` the whole list of situations.
In Claude Code the learning hook shows the same ones: at the start of a session, and next to a prompt that a skill
covers. Suggestions are for the person to pick; nothing here runs a command, and the prompt is never stored.
`sdlc.py profiles` shows, detects or sets the languages of the project.
"""
import datetime
import json
import os
from pathlib import Path
import re
import shutil

MAX_TIPS = 3
SDLC = ('python' if os.name == 'nt' else 'python3') + ' scripts/sdlc.py '

# (skill, situation, pattern in the prompt, what the skill does). First match wins, so the specific ones come first.
SKILLS = (
    ('incident-investigation-ai', 'Hệ thống đang chạy thật gặp sự cố',
     r'sự cố|\bincident\b|outage|(lỗi|sập|chết|chậm|down|bug).{0,40}(production|\bprod\b|khách hàng|người dùng thật)|(production|\bprod\b).{0,40}(lỗi|sập|down|bug)',
     'lần theo bản phát hành và log, tách giả thuyết khỏi nguyên nhân đã chứng minh'),
    ('code-review-ai', 'Muốn xem lại code vừa sửa', r'\breview\b|(xem|kiểm tra|soát|rà)( lại)? (code|mã|thay đổi|diff)',
     'chọn đúng checklist theo phần vừa sửa và báo lỗi theo mức độ'),
    ('pr-handoff-ai', 'Chuẩn bị mở PR hoặc bàn giao', r'(tạo|mở|viết|chuẩn bị|làm|open|create|write).{0,15}\b(pr|mr|pull request|merge request)\b|bàn giao|\bhandoff\b',
     'soạn PR kèm bằng chứng test và việc còn lại'),
    ('prod-readiness-ai', 'Sắp phát hành', r'\bdeploy\b|\brelease\b|phát hành|lên (production|prod)\b|go.?live',
     'soi 12 cổng chất lượng trước khi phát hành'),
    ('api-contract-ai', 'Thêm hoặc đổi API', r'openapi|swagger|(thêm|đổi|sửa|thiết kế|add|change|design).{0,25}(\bapi\b|endpoint)',
     'chốt hợp đồng API và tương thích trước khi viết code'),
    ('adr-ai', 'Cần ghi lại một quyết định kỹ thuật', r'\badr\b|ghi (lại )?quyết định|decision record',
     'soạn bản nháp quyết định để bạn duyệt'),
    ('spike-ai', 'Phân vân giữa nhiều cách làm', r'\bspike\b|\bpoc\b|so sánh.{0,40}(thư viện|framework|công nghệ|cách|giải pháp|phương án)|nên (dùng|chọn) .{1,40} hay ',
     'thử nhanh từng cách, đo, rồi đề xuất'),
    ('architecture-design-ai', 'Thiết kế tính năng hoặc hệ thống lớn', r'kiến trúc|architecture|thiết kế (hệ thống|giải pháp|module)|system design',
     'nêu yêu cầu, các phương án và đánh đổi'),
    ('debt-discovery-ai', 'Muốn biết code đang nợ những gì', r'nợ kỹ thuật|technical debt|tech debt|code (cũ|bẩn|rối)',
     'gom và xếp hạng các khoản nợ kỹ thuật'),
    ('maintenance-review-ai', 'Bảo trì định kỳ', r'(nâng cấp|cập nhật|update|upgrade).{0,20}(thư viện|dependenc|package)|bảo trì',
     'xem thư viện, tài liệu lệch và rủi ro khi chạy'),
    ('test-verification-ai', 'Cần viết hoặc chạy test', r'(viết|thêm|bổ sung|chạy|write|add|run).{0,15}\b(unit ?)?tests?\b|kiểm thử',
     'chọn test theo phần bị ảnh hưởng và ghi kết quả thật'),
    ('recover-control-ai', 'AI sửa nhiều quá, không nắm được code nữa', r'(không|chẳng) (còn )?(hiểu|nắm|kiểm soát).{0,20}(code|mã|project|dự án)',
     'kiểm kê lại code và lấy lại quyền kiểm soát'),
    ('metrics-ai', 'Muốn xem số liệu giao hàng', r'số liệu|\bmetrics?\b|\bdora\b|velocity', 'báo cáo từ lịch sử git, không đoán'),
)
DEPENDENCIES = re.compile(r'(^|/)(pom\.xml|build\.gradle(\.kts)?|package(-lock)?\.json|poetry\.lock|pyproject\.toml|requirements[^/]*\.txt|Cargo\.(toml|lock)|go\.(mod|sum)|Package\.(swift|resolved))$')

SETTINGS = ('.claude/settings.json', '.mcp.json', '.cursorignore', '.cursor/hooks.json', '.cursor/mcp.json', '.vscode/mcp.json')


def ask(text):
    return 'Nói với AI: "%s"' % text


def enabled(core, root):
    try:
        return (core.read_json(Path(root) / '.ai-sdlc/project.json').get('tips') or {}).get('enabled', True) is not False
    except (OSError, ValueError, AttributeError):
        return False


def labels(core, root, ids):
    names = {p['id']: p['title'] for p in core.read_json(Path(root) / '.ai-sdlc/catalog.json')['profiles']}
    return ', '.join(names.get(i, i) for i in ids)


def undeclared(core, root, config):
    """{profile: evidence} for languages in the code that project.json does not name."""
    declared = set(config.get('profiles') or [])
    repo = core.gates().repo_of(core, root)
    return {p: why for p, why in core.installer().detect_profiles(repo).items() if p not in declared}


# --- suggestions from the state of the project ----------------------------------------------------

def setup_tips(core, root, config):
    missing = undeclared(core, root, config)
    if missing:
        yield ('profiles', 'Project có %s (%s) nhưng chưa khai, nên checklist review của ngôn ngữ này chưa được dùng.' % (
            labels(core, root, missing), '; '.join(missing.values())), SDLC + 'profiles auto')
    if not any(name.split('.')[0] in ('unit', 'build') for name in core.project_commands(root)):
        yield ('commands', 'Chưa khai lệnh build và test, nên AI không tự kiểm được việc mình làm.',
               ask('Tìm lệnh build và test của project này rồi điền vào commands trong .ai-sdlc/project.json cho tôi duyệt'))
    context = core.read_json(Path(root) / '.ai-sdlc/context.json')
    if not context.get('rules'):
        yield ('context', 'Chưa có quy tắc nghiệp vụ, AI phải đoán khi gặp chỗ chưa rõ.',
               ask('Đọc .ai-sdlc/templates/init-prompt.md, hỏi tôi rồi soạn nháp .ai-sdlc/context.json'))


def work_tips(core, root, config):
    repo = core.gates().repo_of(core, root)
    try:
        changes = core.collect_changes(repo, 'HEAD')
    except ValueError:  # no commit yet
        return
    install = core.installer()  # what the installer itself wrote is not the person's change
    changes = {p: t for p, t in changes.items() if not install.OWNED.fullmatch(p) and p not in install.BLOCK_FILES and p not in SETTINGS}
    code = {p: t for p, t in changes.items() if not core.PLAN_IGNORED.search(p)}
    if code:
        receipt = core.gates()._load(root)
        now = core.gates().fingerprint(repo)
        sources = core.load_sources(root)
        if (receipt.get('review') or {}).get('fingerprint') != now:
            chosen = [s['category'] for s in core.review_plan(sources, code)[0] if not s['category']['always'] or s['category']['profile']]
            yield ('review', '%d file code đã sửa, chưa review bản hiện tại.%s' % (
                len(code), ' Nên soi thêm: %s.' % ', '.join(c['title'] for c in chosen[:3]) if chosen else ''),
                ask('Dùng skill code-review-ai để review thay đổi chưa commit'))
        checks = core.gates()._config(core, root)['required']
        declared = [n for n in core.project_commands(root) if n.split('.')[0] in checks]
        run = receipt.get('run') or {}
        if declared and (run.get('fingerprint') != now or run.get('result') != 'PASS'):
            yield ('gate', 'Code đã đổi kể từ lần test đạt gần nhất.' if run else 'Chưa có lần test nào được ghi lại cho code này.',
                   SDLC + 'gate run')
        touched = [p for p in code if DEPENDENCIES.search(p)] or [p for p in changes if DEPENDENCIES.search(p)]
        if touched and shutil.which('aisdlc'):
            yield ('dependencies', 'Vừa đổi thư viện (%s).' % core.plain(touched[0]), 'aisdlc research deps . --fail-on high')
        return
    try:
        ahead = int(core.git(repo, 'rev-list', '--count', '@{upstream}..HEAD').strip() or 0)
    except ValueError:  # no upstream
        ahead = 0
    if ahead:
        yield ('handoff', '%d commit chưa đẩy lên.' % ahead, ask('Dùng skill pr-handoff-ai để soạn PR kèm bằng chứng test'))


def care_tips(core, root, config):
    learner = core.learner()
    if learner.enabled(core, root):
        waiting = [l for l in learner.lessons(core, root).values() if l['status'] == 'needs-review']
        if waiting:
            yield ('lessons', '%d bài học đang chờ bạn duyệt.' % len(waiting), SDLC + 'learn')
        database = core.installer().target_path(root, learner.STATE_DB)
        again = [i for i in learner.incidents(core, root).values()
                 if i.get('state') == 'open' and i.get('count', 0) >= 3] if database.is_file() else []
        if again:
            item = max(again, key=lambda i: i['count'])
            yield ('repeated', 'Lệnh "%s" đã lỗi %d lần.' % (core.plain(item['command'])[:60], item['count']),
                   ask('Tìm nguyên nhân gốc của lỗi lặp lại này, đừng sửa thử nữa'))
    else:
        yield ('learning', 'Tự học đang tắt: lỗi lặp lại sẽ không được rút kinh nghiệm.', SDLC + 'learn enable')
    if shutil.which('aisdlc'):
        wire = core.wiring()
        able = [p for p in wire.providers_of(core, root) if p in wire.FILES['guard']]
        if able and not any(wire.status(core, root, 'guard', able).values()):
            yield ('guard', 'Máy đã có aisdlc nhưng chưa bật chặn lệnh nguy hiểm.', SDLC + 'guard enable')


def collect(core, root):
    """[{id, text, do}], the most useful first. One part that fails never hides the others."""
    config, found = core.read_json(Path(root) / '.ai-sdlc/project.json'), []
    for part in (work_tips, setup_tips, care_tips):
        try:
            found += [dict(id=i, text=t, do=d) for i, t, d in part(core, root, config)]
        except (OSError, ValueError, KeyError, TypeError, AttributeError):
            continue
    return found


# --- Claude Code hook -----------------------------------------------------------------------------

def first_time(core, root, key):
    """True once per key. Kept in state.db, which git ignores."""
    learner = core.learner()
    with learner.locked(core, root) as conn:
        if conn.execute('SELECT 1 FROM meta WHERE key=?', (key,)).fetchone():
            return False
        week = (datetime.date.today() - datetime.timedelta(days=7)).isoformat()
        conn.execute("DELETE FROM meta WHERE key LIKE 'tip:%' AND value < ?", (week,))
        conn.execute('INSERT INTO meta VALUES (?,?)', (key, datetime.date.today().isoformat()))
    return True


def on_start(core, root):
    """At most two suggestions, each at most once a day."""
    if not enabled(core, root):
        return {}
    today = datetime.date.today().isoformat()
    fresh = []
    for tip in collect(core, root):
        if len(fresh) < 2 and first_time(core, root, 'tip:%s:%s' % (tip['id'], today)):
            fresh.append(tip)
    if not fresh:
        return {}
    return {'systemMessage': 'Gợi ý AI SDLC (tắt: %stips off)\n%s' % (SDLC, '\n'.join('- %s %s' % (t['text'], t['do']) for t in fresh))}


def match(prompt):
    text = prompt.strip()[:500]
    if text.startswith(('/', '$')) or re.search(r'\b[a-z-]+-ai\b', text):  # the person already picked a skill
        return None
    return next((s for s in SKILLS if re.search(s[2], text, re.I)), None)


def on_prompt(core, root, prompt, session):
    """Names the skill that covers this request, once per skill and session."""
    found = match(prompt)
    if not found or not enabled(core, root) or not (Path(root) / '.claude/skills' / found[0]).is_dir():
        return {}
    if not first_time(core, root, 'tip:%s:%s' % (found[0], core.learner().short_hash(session or 'cli', 8))):
        return {}
    return {'systemMessage': 'Gợi ý AI SDLC: việc này có skill /%s, %s.' % (found[0], found[3])}


# --- commands -------------------------------------------------------------------------------------

def show_all():
    print('Khi nào dùng gì. Gõ tên skill trong Claude Code (/tên), hoặc nói "dùng skill <tên>" với công cụ AI khác.\n')
    for name, when, _, what in SKILLS:
        print('- %s: %s\n    %s' % (when, name, what))
    print('\nLệnh hay dùng:')
    for command, what in (('tips', 'gợi ý theo tình trạng hiện tại'), ('review-plan --base main --summary', 'nhánh này cần soi mục nào'),
                          ('gate run', 'chạy test và ghi bằng chứng'), ('learn', 'bài học đã rút ra'), ('status', 'kiểm tra bộ cài')):
        print('- %s%s: %s' % (SDLC, command, what))


def set_config(core, root, key, value):
    config = core.read_json(Path(root) / '.ai-sdlc/project.json')
    if config.get(key) != value:
        config[key] = value
        core.write_text(root, '.ai-sdlc/project.json', json.dumps(config, ensure_ascii=False, indent=2) + '\n')
        core.generate(root)


def profiles(core, root, choice):
    config = core.read_json(Path(root) / '.ai-sdlc/project.json')
    current = config.get('profiles') or []
    if choice is None:
        print('Đang khai: ' + (labels(core, root, current) or 'chưa có'))
        for name, why in undeclared(core, root, config).items():
            print('Nhận ra thêm: %s (%s)' % (labels(core, root, [name]), why))
        print('Đổi: %sprofiles auto, hoặc profiles <id,id>. Có: %s' % (SDLC, ', '.join(
            p['id'] for p in core.read_json(Path(root) / '.ai-sdlc/catalog.json')['profiles'])))
        return 0
    if choice == 'auto':  # adds what the code shows, never drops what a person declared
        picked = current + list(undeclared(core, root, config))
    else:
        picked = [] if choice == 'none' else list(dict.fromkeys(p for p in re.split(r'[,\s]+', choice) if p))
        if picked:
            core.selected_criteria(core.load_sources(root), picked)  # ValueError for an unknown id
    set_config(core, root, 'profiles', picked)
    print('Ngôn ngữ: ' + (labels(core, root, picked) or 'chưa nhận ra ngôn ngữ nào'))
    return 0


def main(core, args):
    root = Path(args.root).resolve()
    if args.command == 'profiles':
        return profiles(core, root, args.choice)
    if args.action in ('on', 'off'):
        set_config(core, root, 'tips', {'enabled': args.action == 'on'})
        print('Gợi ý trong Claude Code: ' + ('bật' if args.action == 'on' else 'tắt'))
        return 0
    if args.all:
        show_all()
        return 0
    found, limit = collect(core, root), max(1, args.max)
    if args.json:
        print(json.dumps(found, ensure_ascii=False))
        return 0
    for number, tip in enumerate(found[:limit], 1):
        print('%d. %s\n   → %s' % (number, tip['text'], tip['do']))
    if not found:
        print('Mọi thứ đang ổn, chưa có gì cần làm.')
    left = len(found) - limit
    print('\n%sXem mọi tình huống: %stips --all' % ('Còn %d gợi ý khác (--max %d). ' % (left, len(found)) if left > 0 else '', SDLC))
    return 0


def add_parsers(sub):
    tips = sub.add_parser('tips', help='What to do next in this project, from its current state')
    tips.add_argument('action', nargs='?', choices=('on', 'off'), help='Show or hide suggestions inside Claude Code')
    tips.add_argument('--all', action='store_true', help='List every situation and the skill for it')
    tips.add_argument('--max', type=int, default=MAX_TIPS)
    tips.add_argument('--json', action='store_true', help='For programs: every suggestion as JSON')
    langs = sub.add_parser('profiles', help='Show, detect or set the languages of this project')
    langs.add_argument('choice', nargs='?', help='auto, none, or ids separated by commas')
