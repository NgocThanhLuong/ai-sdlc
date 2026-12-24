"""Plain-language questions for a person installing AI SDLC in a terminal. Source repository only.

One rule everywhere: pressing Enter picks the complete option, and a wrong answer is asked again.
"""
import os
from pathlib import Path
import re
import shutil

STACKS = {'java-spring': 'Java / Spring', 'typescript-node': 'JavaScript, TypeScript, React, Node.js',
          'python-fastapi': 'Python', 'csharp-aspnet': 'C# / .NET', 'go': 'Go', 'rust': 'Rust', 'c-cpp': 'C / C++',
          'swift': 'Swift (macOS, iOS)'}
TOOLS = {'claude': 'Claude Code', 'codex': 'OpenAI Codex', 'copilot': 'GitHub Copilot', 'grok': 'Grok Build'}
# What each choice really contains. tests/test_wizard.py compares these lists with the files and the binary.
HARNESS = {'claude': 'Claude Code: lệnh /harness (dựng đội) và /harness-evolve (rút kinh nghiệm, sửa đội)',
           'codex': 'Codex: skill $harness và các agent đi kèm',
           'copilot': 'Copilot: skill harness-generator',
           'grok': 'Grok Build: chưa có bộ tạo riêng; dùng 6 agent review và skill chung'}
TEAMS = {'fullstack-webapp': 'làm web trọn gói', 'mobile-app-builder': 'làm app di động', 'api-designer': 'thiết kế API',
         'database-architect': 'thiết kế cơ sở dữ liệu', 'cicd-pipeline': 'dựng CI/CD', 'code-reviewer': 'review code',
         'legacy-modernizer': 'hiện đại hóa code cũ', 'microservice-designer': 'chia microservice',
         'test-automation': 'viết bộ test', 'incident-postmortem': 'phân tích sự cố', 'infra-as-code': 'hạ tầng bằng code',
         'data-pipeline': 'luồng dữ liệu', 'security-audit': 'kiểm tra bảo mật', 'performance-optimizer': 'tối ưu tốc độ',
         'open-source-launcher': 'phát hành mã nguồn mở'}
AISDLC = (('Bảo vệ', (('guard', 'chặn lệnh nguy hiểm và mật khẩu dán nhầm'), ('vault', 'cất mật khẩu, token'),
                      ('run', 'chạy lệnh trong sandbox hoặc với bí mật được che'), ('secrets', 'kiểm danh sách bí mật'),
                      ('audit', 'nhật ký không sửa lén được'))),
          ('Cho AI tra cứu', (('mcp', 'AI tra bài học, tài liệu, kế hoạch review'), ('hub', 'chỉ mục tìm kiếm'),
                              ('kb', 'kho tri thức trên trang web local'), ('console', 'trang quản lý local'),
                              ('research', 'tìm trong code, kiểm lỗ hổng và giấy phép thư viện'))),
          ('Khi viết code', (('tool', '66 công cụ Git, file, chất lượng mã, dữ liệu, AI cũng gọi được'),
                             ('env', 'cấu hình theo môi trường'), ('http', 'gọi và kiểm API'), ('mock', 'API giả'),
                             ('db', 'xem SQLite, PostgreSQL'), ('logs', 'gom và tìm log'), ('mail', 'hộp thư giả'),
                             ('fault', 'giả lập mạng lỗi'), ('trace', 'xem đường đi của request'), ('bench', 'đo thời gian'),
                             ('profile', 'tìm chỗ chậm'))),
          ('Nhiều AI cùng làm', (('agents', 'một AI chia việc, nhiều AI làm, bạn duyệt'),)),
          ('Công việc và công cụ cho AI worker', (('issue', 'bảng việc kiểu Jira'), ('code', 'khung file, tìm hàm, TODO'),
                                                  ('test-report', 'đọc báo cáo test, tìm test chập chờn'),
                                                  ('json', 'so sánh và kiểm hợp đồng JSON'), ('changelog', 'release note từ git'),
                                                  ('sbom', 'danh sách thư viện, không ra mạng'), ('kit', 'mã hóa, đổi định dạng'),
                                                  ('wait', 'chờ service sẵn sàng'), ('fake', 'dữ liệu test giả'))))
YES, NO = ('', 'y', 'yes', 'c', 'co', 'có', '1'), ('n', 'no', 'k', 'khong', 'không', '0')


class Wizard:
    def __init__(self, install, core, source):
        self.install, self.core, self.source, self.step, self.steps = install, core, source, 0, 0

    def say(self, text=''):
        self.install.say(text)

    def read(self, prompt):
        try:
            return input(prompt).strip()
        except (EOFError, KeyboardInterrupt):
            print()
            raise self.install.Stopped('Đã dừng, chưa ghi gì.')

    def title(self, text, help_text=''):
        self.step += 1
        self.say('\n' + ('[%d/%d] ' % (self.step, self.steps) if self.steps else '') + text)
        for line in help_text.split('\n') if help_text else []:
            self.say('      ' + line)

    def one(self, options):
        """Pick one of [(value, label, explanation)]; the first is the Enter choice."""
        for number, (_, label, text) in enumerate(options, 1):
            self.say('  %d. %s%s' % (number, label, '  (Enter)' if number == 1 else ''))
            if text:
                self.say('       ' + text)
        while True:
            answer = self.read('Gõ số rồi nhấn Enter: ')
            if not answer:
                return options[0][0]
            if answer.isdigit() and 1 <= int(answer) <= len(options):
                return options[int(answer) - 1][0]
            self.say('  Chưa hiểu "%s". Hãy gõ một số từ 1 đến %d.' % (answer, len(options)))

    def many(self, options, chosen, enter):
        """Pick several of [(value, label, explanation)]."""
        for number, (value, label, text) in enumerate(options, 1):
            self.say('  %d. %s%s' % (number, label, '' if not text else ' — ' + text))
        while True:
            answer = self.read('Gõ các số cách nhau bằng dấu cách, 0 = không chọn (Enter = %s): ' % enter).lower()
            if not answer:
                return chosen
            parts = [p for p in re.split(r'[,;\s]+', answer) if p]
            if parts == ['0']:
                return []
            if all(p.isdigit() and 1 <= int(p) <= len(options) for p in parts):
                numbers = {int(p) for p in parts}
                return [o[0] for n, o in enumerate(options, 1) if n in numbers]
            self.say('  Chưa hiểu "%s". Ví dụ: gõ 1 3 để chọn mục 1 và 3.' % answer)

    def yes(self, question):
        while True:
            answer = self.read(question + ' (Enter = có, n = không): ').lower()
            if answer in YES:
                return True
            if answer in NO:
                return False
            self.say('  Hãy nhấn Enter để đồng ý, hoặc gõ n để từ chối.')

    # --- the questions ---

    def project(self):
        here, parent = Path.cwd(), Path(self.source).parent
        guess = here if not self.install.is_source(here) else parent if (parent / '.git').exists() else None
        self.say('\nCài vào project nào?')
        while True:
            answer = self.read('Đường dẫn thư mục project%s: ' % (' (Enter = %s)' % guess if guess else ''))
            path = Path(os.path.expanduser(answer.strip('\'"').replace('\\ ', ' '))) if answer else guess
            if path and path.is_dir() and not self.install.is_source(path):
                return str(path)
            self.say('  Không dùng được thư mục này. Hãy kéo thả thư mục project vào đây, hoặc gõ đường dẫn đầy đủ.')

    def stacks(self, found):
        self.title('Project viết bằng ngôn ngữ nào?', 'Để chọn đúng checklist review code.' + (
            ' Đã tự nhận diện, nhấn Enter nếu đúng.' if found else
            '\nChưa thấy code của ngôn ngữ nào ở dưới. Nhấn Enter để bỏ qua; khi có code, lệnh "sdlc.py profiles auto" tự nhận diện.'))
        names = [STACKS[p] for p in found]
        return self.many([(p, label, 'nhận ra từ ' + found[p] if p in found else '') for p, label in STACKS.items()],
                         list(found), 'tự nhận diện: ' + ' + '.join(names) if names else 'để sau')

    def tools(self):
        self.title('Bạn dùng công cụ AI nào?', 'Mỗi công cụ cần file riêng thì mới đọc được quy trình. Cài dư không ảnh hưởng gì.')
        while True:
            picked = self.many([(k, v, '') for k, v in TOOLS.items()], list(TOOLS), 'tất cả')
            if picked:
                return picked
            self.say('  Cần ít nhất một công cụ.')

    def harness(self, providers):
        self.title('Có cài bộ tạo đội agent (harness) không?',
                   'Bạn mô tả việc, AI dựng một đội agent chia nhau làm, ví dụ một viết code, một kiểm tra. Mỗi công cụ một bộ riêng:\n'
                   + '\n'.join('- ' + HARNESS[p] for p in HARNESS if p in providers))
        core = ('core', 'Chỉ bộ tạo đội' if 'copilot' in providers else 'Có', '')
        if 'copilot' not in providers:  # the ready-made teams exist in Copilot's format only
            return self.one([core, ('none', 'Không', '')])
        teams = ['%s (%s)' % item for item in TEAMS.items()]
        self.say('      %d đội làm sẵn, chỉ Copilot CLI đọc được (nguồn gốc chỉ viết cho Copilot):' % len(teams))
        for start in range(0, len(teams), 3):
            self.say('        ' + ', '.join(teams[start:start + 3]) + (',' if start + 3 < len(teams) else ''))
        return self.one([('all', 'Bộ tạo đội và %d đội làm sẵn cho Copilot' % len(teams), 'Thêm 135 file trong .github/.'),
                         core, ('none', 'Không', '')])

    def learning(self):
        self.title('Cho AI tự rút kinh nghiệm từ lỗi?', 'Lỗi lặp lại sẽ được ghi thành bài học và nhắc lại ở phiên sau. Dữ liệu nằm trong project, '
                   'không gửi đi đâu.\nChạy tự động với Claude Code.')
        return 'on' if self.yes('Bật tự học?') else 'off'

    def tokens(self):
        data = self.core.load_token_options(self.source)['options']
        inner = [o for o in data if o['kind'] == 'builtin']
        outer = [o for o in data if o['kind'] == 'external']
        self.title('Cách tiết kiệm token (có sẵn, không cần cài thêm gì)')
        chosen = self.many([(o['id'], o['title'], o['saves']) for o in inner], [o['id'] for o in inner], 'tất cả')
        self.title('Công cụ ngoài để tiết kiệm token thêm (không bắt buộc)', 'Chỉ thêm hướng dẫn cho AI. Phần mềm thì bạn tự cài sau nếu muốn; không có vẫn chạy bình thường.')
        chosen += self.many([(o['id'], o['title'], '%s (%s)' % (o['saves'], self.core.option_state(o))) for o in outer],
                            [o['id'] for o in outer], 'tất cả')
        return ','.join(chosen) or 'none'

    def ci(self):
        self.title('Thêm bước kiểm tra tự động trên GitHub?', 'Mỗi lần push, GitHub kiểm tra cấu hình SDLC có hợp lệ không.')
        return self.yes('Thêm?')

    def aisdlc(self, args, providers):
        """build, path (use the one on PATH) or skip; what to connect goes into args. Never skipped without a word."""
        have, cargo = shutil.which('aisdlc'), self.install.find_cargo()
        self.steps = 0
        self.title('Cài công cụ aisdlc?', 'Một chương trình chạy trên máy bạn, kèm các công cụ:')
        for group, tools in AISDLC:
            self.say('      %s:' % group)
            for name, text in tools:
                self.say('        %-9s %s' % (name, text))
        self.say('      Mọi công cụ đều có giao diện trên trang "aisdlc console".')
        self.say('      Các phần khác của SDLC vẫn chạy đủ khi không có nó.')
        source_version = self.install.source_info(self.source)['engine_version']
        old = self.install.outdated_aisdlc(source_version)
        if old:
            self.say('  Máy đang có bản %s, nguồn là %s: nên build lại để có công cụ mới.' % (old, source_version))
        if not have and not cargo:
            self.say('  Bỏ qua lần này: cần Rust để build mà máy chưa có. Cài từ https://rustup.rs rồi chạy lại lệnh cài này.')
            return 'path'
        options = [('build', 'Build từ mã nguồn rồi nối vào công cụ AI', 'Lần đầu mất vài phút, tải thư viện từ crates.io.' + (
            ' Máy công ty có phần mềm giám sát: hỏi IT trước.' if os.name == 'nt' else ''))] if cargo else []
        options += [('path', 'Dùng bản đang có và nối vào công cụ AI', have)] if have else []
        options.append(('skip', 'Không', ''))
        # On Windows a program built here is unsigned, so Enter never picks it.
        choice = self.one(sorted(options, key=lambda o: os.name == 'nt' and o[0] == 'build'))
        if choice == 'skip':
            return choice
        files = self.core.wiring().FILES
        wanted = [('guard', 'guard', 'AI bị chặn khi chạy lệnh nguy hiểm'), ('mcp', 'MCP', 'AI tra được bài học và kho tri thức')]
        wanted = [w for w in wanted if any(p in files[w[0]] for p in providers)]
        self.title('Nối phần nào vào công cụ AI?', 'Các công cụ còn lại bạn gọi bằng lệnh "aisdlc <tên>" khi cần.')
        picked = self.many(wanted, [w[0] for w in wanted], 'tất cả')
        args.no_guard, args.no_mcp = args.no_guard or 'guard' not in picked, args.no_mcp or 'mcp' not in picked
        if choice == 'build' and picked and not self.on_path() and self.install.path_line():
            file, line = self.install.path_line()
            self.title('Thư mục chứa aisdlc chưa nằm trên PATH', 'Công cụ AI cần PATH mới gọi được nó. Sẽ thêm một dòng vào %s:\n%s' % (file, line))
            args.add_path = self.yes('Thêm dòng này khi cài?')
        return choice

    def on_path(self):
        folder = str(self.install.cargo_bin())
        return folder in [p.rstrip(os.sep) for p in os.environ.get('PATH', '').split(os.pathsep)]

    def fill(self, args, project, found, need_stack):
        """Turn the answers into the same options the command line takes."""
        stack = need_stack and args.profiles is None
        self.step, self.steps = 0, sum((stack, args.providers is None, args.harness is None, args.learning is None,
                                        not args.no_ci)) + 2 * (args.token_options is None)
        if stack:
            args.profiles = ','.join(self.stacks(found)) or 'none'
        if args.providers is None:
            args.providers = ','.join(self.tools())
        if args.harness is None:
            args.harness = self.harness(list(TOOLS) if args.providers in ('all', 'auto') else args.providers.split(','))
        if args.learning is None:
            args.learning = self.learning()
        if args.token_options is None:
            args.token_options = self.tokens()
        if not args.no_ci:
            args.no_ci = not self.ci()

    def existing(self, old, new):
        self.say('\nProject này đã cài AI SDLC %s.' % old + ('' if old == new else ' Bản mới là %s.' % new))
        return self.one([('all', 'Bổ sung cho đủ tất cả' + ('' if old == new else ' và lên bản mới'), 'Giữ nguyên dữ liệu và cấu hình của bạn.'),
                         ('keep', 'Chỉ cập nhật những phần đang có', ''), ('stop', 'Thoát', '')])

    def conflict(self, conflicts):
        self.say('\n%d file đã có sẵn và khác với bản của SDLC:' % len(conflicts))
        for name, why in conflicts[:15]:
            self.say('  - %s: %s' % (name, why))
        if len(conflicts) > 15:
            self.say('  ... và %d file khác' % (len(conflicts) - 15))
        self.say('Bạn muốn làm gì với các file này?')
        return self.one([('stop', 'Dừng lại để tôi xem trước', 'Chưa ghi gì.'),
                         ('replace', 'Thay bằng bản của SDLC', 'Bản của bạn được lưu trong .ai-sdlc/backup/.'),
                         ('keep', 'Giữ bản của tôi', 'Phần SDLC ở các file đó sẽ thiếu.')])
