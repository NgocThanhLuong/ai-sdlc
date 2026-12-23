"""Deterministic brownfield survey (install doc 5.2). The semantic part is done by `surveyor-ai`."""
from collections import Counter
from pathlib import Path
import re

from .detect import SKIP_DIRS, SOURCE_EXT, _files
from .util import git_out, read_text, write_text

TEST_HINT = re.compile(r'(^|/)(tests?|__tests__|spec)(/|$)|(_test|Test|Tests|\.test|\.spec|IT)\.[A-Za-z]+$|(^|/)test_[^/]+\.py$')
SKIP_HINT = re.compile(r'@Disabled|@Ignore|pytest\.mark\.skip|\bit\.skip\(|\bxit\(|\btest\.skip\(|t\.Skip\(|#\[ignore\]')
TODO_HINT = re.compile(r'\b(TODO|FIXME|HACK|XXX)\b')


def survey(root, detection, out_dir):
    root = Path(root)
    files = _files(root)
    source = [f for f in files if Path(f).suffix in SOURCE_EXT]
    tests = [f for f in source if TEST_HINT.search(f)]
    prod = [f for f in source if f not in tests]
    lang = Counter(Path(f).suffix for f in source)
    skipped, todos, large = [], [], []
    for f in source[:5000]:
        text = read_text(root / f, '') or ''
        lines = text.count('\n') + 1
        if f in tests and SKIP_HINT.search(text):
            skipped.append(f)
        for i, line in enumerate(text.splitlines(), 1):
            if TODO_HINT.search(line):
                todos.append('%s:%d: %s' % (f, i, line.strip()[:120]))
        if lines > 800:
            large.append((f, lines))
    churn = Counter()
    log = git_out(root, 'log', '--since=180.days', '--name-only', '--pretty=format:')
    for name in log.splitlines():
        if name.strip() and Path(name).suffix in SOURCE_EXT:
            churn[name.strip()] += 1
    top_dirs = Counter(Path(f).parts[0] if len(Path(f).parts) > 1 else '.' for f in prod)
    entry_re = re.compile(r'@SpringBootApplication|if __name__ == .__main__.|func main\(\)|fn main\(\)|'
                          r'app = FastAPI\(|createServer\(|express\(\)|static void Main\(')
    entries = [f for f in prod[:5000] if entry_re.search(read_text(root / f, '') or '')]

    det = detection
    stack = ['# Khảo sát: stack và lệnh', '', '> Bản nháp do `ai-sdlc init` sinh (phần tất định). Chờ người xác nhận.', '',
             '| Mục | Phát hiện | Mức chắc chắn |', '|---|---|---|',
             '| Profile | %s | %s |' % (', '.join(det['profiles']) or 'không khớp profile nào',
                                         'cao' if det['profiles'] else 'thấp'),
             '| Hệ build | %s | cao |' % (det.get('build') or 'không rõ')]
    for key, value in det.get('commands', {}).items():
        stack.append('| Lệnh %s | `%s` | trung bình, cần xác nhận |' % (key, value))
    for comp in det.get('components', []):
        stack.append('| Component `%s` | %s | cao |' % (comp['path'], ', '.join(comp['profiles']) or 'không rõ'))
    stack.append('| CI hiện có | %s | cao |' % (', '.join(det.get('existing_ci', [])) or 'không có'))
    stack.append('| Git hook | %s | cao |' % (det.get('hook_manager') or 'không có'))
    stack += ['', '## Ngôn ngữ', '', '| Đuôi | Số file |', '|---|---|']
    stack += ['| %s | %d |' % (ext, n) for ext, n in lang.most_common()]

    test_md = ['# Khảo sát: test', '', '| Chỉ số | Giá trị |', '|---|---|',
               '| File mã nguồn (không tính test) | %d |' % len(prod),
               '| File test | %d |' % len(tests),
               '| Tỷ lệ file test / file mã | %s |' % ('%.2f' % (len(tests) / len(prod)) if prod else 'n/a'),
               '| File test có test bị skip | %d |' % len(skipped), '']
    if skipped:
        test_md += ['## Test bị skip', ''] + ['- `%s`' % f for f in skipped[:50]] + ['']
    test_md += ['Đánh giá vùng chưa có test do `surveyor-ai` bổ sung.', '']

    arch = ['# Khảo sát: kiến trúc', '', '> Phần tất định. `surveyor-ai` bổ sung module, boundary, luồng dữ liệu, sơ đồ.', '',
            '## Thư mục mã nguồn chính', '', '| Thư mục | Số file |', '|---|---|']
    arch += ['| `%s` | %d |' % (d, n) for d, n in top_dirs.most_common(20)]
    arch += ['', '## Điểm vào', ''] + (['- `%s`' % f for f in entries[:30]] or ['- (không tìm thấy)'])
    arch += ['', '## File thay đổi nhiều (180 ngày)', ''] + (
        ['- `%s`: %d lần' % (f, n) for f, n in churn.most_common(15)] or ['- (không có lịch sử)'])
    arch.append('')

    debt = ['# Khảo sát: ứng viên nợ kỹ thuật', '', '> Chỉ là ứng viên. Người xác nhận mới ghi vào `debt.json` (`Detected`).', '',
            '## File lớn (> 800 dòng)', ''] + (['- `%s`: %d dòng' % (f, n) for f, n in sorted(large, key=lambda x: -x[1])[:30]]
                                              or ['- (không có)'])
    debt += ['', '## TODO / FIXME (%d)' % len(todos), ''] + ['- %s' % t for t in todos[:100]]
    debt.append('')

    out = Path(out_dir)
    write_text(out / 'stack.md', '\n'.join(stack) + '\n')
    write_text(out / 'tests.md', '\n'.join(test_md))
    write_text(out / 'architecture.md', '\n'.join(arch))
    write_text(out / 'debt-candidates.md', '\n'.join(debt))
    return {'source_files': len(prod), 'test_files': len(tests), 'todos': len(todos), 'large_files': len(large)}
