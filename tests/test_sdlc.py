import hermetic  # noqa: F401  (first: hides the machine's own cargo and aisdlc)
import contextlib
import copy
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('sdlc', ROOT / 'scripts/sdlc.py')
sdlc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sdlc)


class StarterTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        shutil.copytree(ROOT / '.ai-sdlc', self.root / '.ai-sdlc')
        self.sources = sdlc.load_sources(self.root)

    def write_source(self, name, data):
        (self.root / '.ai-sdlc' / (name + '.json')).write_text(json.dumps(data), encoding='utf-8')

    def report(self, profiles=None):
        profiles = profiles or ['java-spring']
        results = []
        for c in sdlc.selected_criteria(self.sources, profiles):
            if c['when'] == 'always':
                results.append({'id': c['id'], 'status': 'Pass',
                                'evidence_refs': ['example://review/' + c['id']],
                                'evidence_commit': 'example-commit'})
            else:
                results.append({'id': c['id'], 'status': 'N/A',
                                'reason': 'Example scope does not affect ' + c['when']})
        coverage = []
        for cat in self.sources['review-checks']['categories']:
            if cat['profile'] is None or cat['profile'] in profiles:
                coverage.append({'category': cat['id'], 'status': 'Reviewed' if cat['always'] else 'N/A',
                                 'notes': 'Example: ' + cat['title']})
        return {'schema_version': '1.0', 'example': True, 'review_coverage': coverage,
                'commit': 'example-commit', 'context_revision': '1',
                'source_hash': sdlc.content_hash(self.sources),
                'profiles': profiles, 'impacts': [], 'results': results, 'findings': [],
                'verification_runs': [
                    {'kind': 'build', 'command': 'EXAMPLE build', 'commit': 'example-commit',
                     'status': 'Pass', 'exit_code': 0, 'evidence_ref': 'example://build'},
                    {'kind': 'unit', 'command': 'EXAMPLE unit', 'commit': 'example-commit',
                     'status': 'Pass', 'exit_code': 0, 'evidence_ref': 'example://unit',
                     'discovered': 1, 'executed': 1, 'skipped': 0, 'failed': 0}]}

    def validate(self, report, **kwargs):
        return sdlc.validate_review(self.root, report, kwargs.get('commit', 'example-commit'),
            kwargs.get('revision', '1'), kwargs.get('profiles', ['java-spring']),
            kwargs.get('allow_example', True))

    def test_generate_and_check(self):
        self.assertEqual(sdlc.generate(self.root), len(sdlc.projection_files(self.sources)))
        self.assertEqual(sdlc.check_projections(self.root), [])

    def test_same_criterion_ids_for_human_and_ai(self):
        sdlc.generate(self.root)
        for profile in self.sources['catalog']['profiles']:
            pid = profile['id']
            human = (self.root / 'generated/pr' / (pid + '.md')).read_text(encoding='utf-8')
            ai = sdlc.read_json(self.root / 'generated/ai' / (pid + '-AI.json'))
            self.assertTrue(all('| ' + c['id'] + ' |' in human for c in ai['criteria']))
            self.assertIn(ai['source_hash'], human)

    def test_stale_source_rejected(self):
        sdlc.generate(self.root)
        cat = self.sources['catalog']
        cat['common'][0]['requirement'] += ' Changed.'
        self.write_source('catalog', cat)
        self.assertTrue(sdlc.check_projections(self.root))

    def test_manual_projection_edit_rejected(self):
        sdlc.generate(self.root)
        p = self.root / 'generated/pr/go.md'
        p.write_text(p.read_text(encoding='utf-8') + 'manual edit', encoding='utf-8')
        self.assertTrue(sdlc.check_projections(self.root))

    def test_obsolete_generated_profile_rejected(self):
        sdlc.generate(self.root)
        (self.root / 'generated/pr/obsolete.md').write_text('old')
        self.assertTrue(sdlc.check_projections(self.root))

    def test_valid_demo_report(self):
        self.assertEqual(self.validate(self.report()), [])

    def test_demo_cannot_pass_live_validation(self):
        self.assertTrue(self.validate(self.report(), allow_example=False))

    def test_live_draft_and_unconfigured_rejected(self):
        r = self.report(); r['example'] = False
        self.assertTrue(self.validate(r))

    def test_commit_revision_hash_mismatch(self):
        r = self.report(); r['source_hash'] = 'stale'
        self.assertTrue(self.validate(r, commit='new', revision='2'))

    def test_omitted_and_duplicate_criteria_rejected(self):
        r = self.report(); r['results'].pop()
        self.assertTrue(self.validate(r))
        r = self.report(); r['results'].append(r['results'][0])
        self.assertTrue(self.validate(r))

    def test_fail_notrun_and_invalid_status_rejected(self):
        for status in ('Fail', 'NotRun', 'unknown'):
            r = self.report(); r['results'][0]['status'] = status
            self.assertTrue(self.validate(r))

    def test_always_na_rejected(self):
        r = self.report(); r['results'][0].update(status='N/A', reason='convenience')
        self.assertTrue(self.validate(r))

    def test_conditional_na_reason_required(self):
        r = self.report()
        next(x for x in r['results'] if x['status'] == 'N/A')['reason'] = ''
        self.assertTrue(self.validate(r))

    def test_applicable_na_rejected(self):
        r = self.report(); r['impacts'] = ['api']
        self.assertTrue(self.validate(r))

    def test_evidence_missing_or_wrong_commit(self):
        r = self.report(); r['results'][0]['evidence_refs'] = []
        self.assertTrue(self.validate(r))
        r = self.report(); r['results'][0]['evidence_commit'] = 'other'
        self.assertTrue(self.validate(r))

    def test_zero_tests_and_failed_command_rejected(self):
        r = self.report(); r['verification_runs'][1].update(discovered=0, executed=0)
        self.assertTrue(self.validate(r))
        r = self.report(); r['verification_runs'][0]['exit_code'] = 1
        self.assertTrue(self.validate(r))

    def test_skips_need_reason(self):
        r = self.report(); r['verification_runs'][1].update(discovered=2, skipped=1)
        self.assertTrue(self.validate(r))

    def test_blocking_finding_rejected(self):
        r = self.report(); r['findings'] = [self.finding(severity='high', status='open')]
        self.assertEqual(self.validate(r), ['Finding 1: unresolved blocking finding'])
        r['findings'][0].update(status='resolved', resolution='example://fix')
        self.assertEqual(self.validate(r), [])

    def test_multiple_profiles_union(self):
        profiles = ['java-spring', 'go']
        r = self.report(profiles)
        self.assertEqual(self.validate(r, profiles=profiles), [])
        self.assertTrue(self.validate(r, profiles=['java-spring']))

    def test_suffix_cycle_missing_dependency_and_child(self):
        for mutation in ('suffix', 'cycle', 'dependency', 'child'):
            src = copy.deepcopy(self.sources)
            wf = src['workflows']['workflows'][1]
            if mutation == 'suffix': wf['id'] = 'missing-ai-suffix'
            if mutation == 'cycle': wf['steps'][0]['depends_on'] = ['handoff']
            if mutation == 'dependency': wf['steps'][0]['depends_on'] = ['missing']
            if mutation == 'child': wf['steps'][0]['calls'] = 'missing'
            self.assertTrue(sdlc.definition_errors(src))

    def test_unsafe_profile_path_rejected(self):
        src = copy.deepcopy(self.sources)
        src['catalog']['profiles'][0]['id'] = '../../escape'
        with self.assertRaises(ValueError): sdlc.projection_files(src)

    def test_windows_reserved_category_rejected(self):
        src = copy.deepcopy(self.sources)
        cat = src['review-checks']['categories'][0]
        for check in src['review-checks']['checks']:
            if check['category'] == cat['id']:
                check['category'], check['id'] = 'AUX', 'AUX-' + check['id'].split('-')[-1]
        cat['id'] = 'AUX'
        self.assertTrue(any('reserved device name' in e for e in sdlc.definition_errors(src)))

    def test_skill_suffix_and_missing_skill_file(self):
        src = copy.deepcopy(self.sources)
        src['workflows']['skills'][0]['id'] = 'missing-suffix'
        self.assertTrue(sdlc.definition_errors(src))
        path = self.root / src['workflows']['skills'][0]['relative_path']
        path.unlink()
        self.assertTrue(sdlc.skill_file_errors(self.root, self.sources))

    def test_skill_frontmatter_mismatch(self):
        skill = self.sources['workflows']['skills'][0]
        path = self.root / skill['relative_path']
        path.write_text('---\nname: wrong-ai\n---\n')
        self.assertTrue(sdlc.skill_file_errors(self.root, self.sources))

    def test_context_approved_with_unknowns_rejected(self):
        src = copy.deepcopy(self.sources)
        src['context'].update(status='approved', approval={'by': 'example'})
        self.assertTrue(sdlc.definition_errors(src))

    def test_closed_debt_needs_evidence_and_reviewer(self):
        ledger = sdlc.read_json(self.root / '.ai-sdlc/debt.json')
        self.assertEqual(sdlc.validate_debt(ledger), [])
        ledger['items'][0]['status'] = 'Closed'
        self.assertTrue(sdlc.validate_debt(ledger))
        ledger['items'][0].update(closure_evidence=['example://fix'], reviewed_by='example-reviewer')
        self.assertEqual(sdlc.validate_debt(ledger), [])

    def test_deferred_debt_needs_date(self):
        ledger = sdlc.read_json(self.root / '.ai-sdlc/debt.json')
        ledger['items'][0]['status'] = 'Deferred'
        self.assertTrue(sdlc.validate_debt(ledger))

    @staticmethod
    def finding(**changes):
        base = {'check_id': 'COR-01', 'severity': 'high', 'status': 'open', 'location': 'a/B.java:10',
                'summary': 'Off by one', 'failure_scenario': 'size=0 reads index -1'}
        base.update(changes)
        return base

    def test_finding_rules(self):
        cases = [
            ({'check_id': 'COR-99'}, 'known review check'), ({'check_id': None}, 'known review check'),
            ({'check_id': []}, 'known review check'), ({'location': ''}, 'missing location'),
            ({'failure_scenario': ''}, 'missing failure_scenario'),
            ({'severity': 'low', 'disposition': 'DEBT-1'}, 'severity_reason'),
            ({'check_id': 'MNT-02', 'severity': 'low'}, 'needs disposition'),
            ({'status': 'resolved'}, 'needs resolution'), ({'severity': 'urgent'}, 'invalid classification')]
        for changes, message in cases:
            r = self.report(); r['findings'] = [self.finding(**changes)]
            self.assertTrue(any(message in e for e in self.validate(r)), changes)
        r = self.report()
        r['findings'] = [self.finding(check_id='OTHER', severity='medium', disposition='DEBT-1')]
        self.assertEqual(self.validate(r), [])

    def test_review_coverage_rules(self):
        r = self.report(); r['review_coverage'].pop()
        self.assertTrue(self.validate(r))
        r = self.report(); r['review_coverage'][0]['notes'] = ' '
        self.assertIn('Review coverage needs notes: REQ', self.validate(r))
        r = self.report(); r['review_coverage'][0]['status'] = 'NotReviewed'
        self.assertIn('Category not reviewed: REQ', self.validate(r))
        for required in ('SEC', 'JVL', 'SPC'):
            r = self.report()
            next(x for x in r['review_coverage'] if x['category'] == required)['status'] = 'N/A'
            self.assertIn('Category is always required: ' + required, self.validate(r))
        r = self.report(); r['impacts'] = ['db']
        self.assertTrue(any(e.startswith('Impact db needs') for e in self.validate(r)))
        next(x for x in r['review_coverage'] if x['category'] == 'SPD')['status'] = 'Reviewed'
        self.assertFalse(any(e.startswith('Impact db needs') for e in self.validate(r)))

    def test_review_catalog_rules(self):
        mutations = [
            lambda d: d['checks'].append(dict(d['checks'][0])),
            lambda d: d['checks'][0].update(criterion='G99.01'),
            lambda d: d['checks'][0].update(criterion='J01'),
            lambda d: d['checks'][0].update(severity='urgent'),
            lambda d: d['checks'][0].update(look_for=''),
            lambda d: d['categories'][0].update(id='../X'),
            lambda d: d['categories'][-1].update(paths=['(']),
            lambda d: d['categories'][-1].update(paths=[], content=[]),
            lambda d: d['categories'][-1].update(impacts=['unknown']),
            lambda d: d['profile_files'].pop('go')]
        self.assertEqual(sdlc.review_check_errors(self.sources), [])
        for number, mutate in enumerate(mutations):
            src = copy.deepcopy(self.sources)
            mutate(src['review-checks'])
            self.assertTrue(sdlc.review_check_errors(src), number)

    def plan(self, changes, **kwargs):
        selected, _ = sdlc.review_plan(self.sources, changes, **kwargs)
        return {s['category']['id'] for s in selected}

    def test_review_plan_selection(self):
        always = {c['id'] for c in self.sources['review-checks']['categories'] if c['always'] and not c['profile']}
        self.assertEqual(self.plan({}), always)
        self.assertEqual(self.plan({'docs/kafka.md': '@KafkaListener @Transactional'}), always)
        expected = {
            'src/main/java/a/OrderService.java': ('@Transactional', {'JVL', 'SPC', 'SPT'}),
            'src/main/java/a/SecurityConfig.java': ('SecurityFilterChain', {'SPS'}),
            'src/main/java/a/Listener.java': ('@KafkaListener', {'SPM', 'EVT'}),
            'src/main/java/a/OrderRepository.java': ('JpaRepository', {'SPD', 'DAT'}),
            'src/main/resources/db/migration/V2__a.sql': ('alter table a', {'MIG', 'SPD'}),
            'src/main/resources/application-prod.yml': ('management.endpoints: x', {'SPO', 'CFG'}),
            'build.gradle': ('implementation "x"', {'DEP', 'SPQ'}),
            'web/src/App.tsx': ('useEffect(() => {})', {'UI', 'RCT', 'JSL'}),
            'server/main.py': ('async def a(): pass', {'PYL', 'PYF'}),
            'cmd/main.go': ('package main', {'GOL'}), 'src/a.c': ('int a;', {'CCP'}),
            'Dockerfile': ('FROM x', {'DKR'}), 'docker-compose.prod.yml': ('services:', {'DKR', 'DPL'}),
            'k8s/app.yaml': ('kind: Deployment', {'K8S'}), 'infra/main.tf': ('resource', {'IAC'}),
            'web/nginx.conf': ('proxy_pass', {'NWK'}), '.github/workflows/ci.yml': ('run: x', {'CIC'}),
            'scripts/a.sh': ('set -e', {'SHL'}), 'compose.yaml': ('image: postgres:16', {'DKR', 'DBO'})}
        for path, (text, ids) in expected.items():
            self.assertTrue(ids <= self.plan({path: text}), (path, ids - self.plan({path: text})))
        python = self.plan({'a/pool.py': 'ThreadPoolExecutor Thread @Retryable'})
        self.assertFalse({'JVL', 'JVC', 'SPX'} & python)
        self.assertNotIn('GOL', self.plan({'main.go': ''}, profiles=['java-spring']))
        self.assertIn('K8S', self.plan({}, extra=['K8S']))
        with self.assertRaises(ValueError): self.plan({}, extra=['NOPE'])
        with self.assertRaises(ValueError): self.plan({}, profiles=['cobol'])

    def git_repo(self):
        repo = self.root / 'repo with space'
        repo.mkdir()
        def run(*args):
            subprocess.run(['git', '-C', str(repo), '-c', 'user.name=t', '-c', 'user.email=t@example.test',
                            '-c', 'commit.gpgsign=false'] + list(args), check=True, stdout=subprocess.PIPE,
                           stderr=subprocess.PIPE)
        run('init')
        (repo / 'A.java').write_text('@PreAuthorize("x")\nclass A {}\n')
        (repo / 'old.sql').write_text('-- a/x\nselect 1;\n')
        run('add', '.'); run('commit', '-m', 'one')
        return repo, run

    def test_collect_changes(self):
        repo, run = self.git_repo()
        (repo / 'A.java').write_text('class A {}\n')
        (repo / 'old.sql').unlink()
        (repo / 'mới.py').write_text('import asyncio\n', encoding='utf-8')
        (repo / '.env').write_text('TOKEN=do-not-read\n')
        (repo / 'bin.dat').write_bytes(b'\0\1')
        changes = sdlc.collect_changes(repo, 'HEAD')
        self.assertEqual(set(changes), {'A.java', 'old.sql', 'mới.py', '.env', 'bin.dat'})
        self.assertIn('@PreAuthorize', changes['A.java'])
        self.assertIn('-- a/x', changes['old.sql'])
        self.assertIn('asyncio', changes['mới.py'])
        self.assertEqual((changes['.env'], changes['bin.dat']), ('', ''))
        run('add', 'A.java'); run('commit', '-m', 'two')
        self.assertEqual(set(sdlc.collect_changes(repo, 'HEAD~1', 'HEAD')), {'A.java'})
        for ref in ('missing', '--output=/tmp/x'):
            with self.assertRaises(ValueError): sdlc.collect_changes(repo, ref)

    def test_plan_render_and_coverage_template(self):
        changes = {'src/A.java': '@Transactional'}
        selected, skipped = sdlc.review_plan(self.sources, changes)
        full = sdlc.render_plan(self.sources, changes, selected, skipped, 'x')
        high = sdlc.render_plan(self.sources, changes, selected, skipped, 'x', min_severity='high')
        short = sdlc.render_plan(self.sources, changes, selected, skipped, 'x', summary=True)
        self.assertIn('SPT-01', full)
        self.assertNotIn('| MNT-02 |', high)
        self.assertNotIn('SPT-01', short)
        self.assertLess(len(short) * 5, len(full))
        rows = sdlc.coverage_template(self.sources, selected, ['java-spring'])
        self.assertEqual({r['category'] for r in rows}, {r['category'] for r in self.report()['review_coverage']})
        r = self.report(); r['review_coverage'] = rows
        self.assertTrue(self.validate(r))

    def test_token_options_definition(self):
        data = sdlc.load_token_options(self.root)
        self.assertEqual(sdlc.token_option_errors(data), [])
        ext = next(o for o in data['options'] if o['kind'] == 'external')
        ext['recommended'] = True
        self.assertTrue(sdlc.token_option_errors(data))
        data = sdlc.load_token_options(self.root); data['ignore_patterns'].append('../x')
        self.assertTrue(sdlc.token_option_errors(data))

    def test_token_selection_parsing(self):
        data = sdlc.load_token_options(self.root)
        self.assertEqual(sdlc.parse_selection(data, 'none'), [])
        self.assertEqual(sdlc.parse_selection(data, '2, ignore-context'), ['ignore-context', 'compact-output'])
        chosen = sdlc.parse_selection(data, '')
        self.assertTrue(chosen)
        self.assertTrue(all(o['kind'] == 'builtin' for o in data['options'] if o['id'] in chosen))
        for bad in ('99', 'unknown'):
            with self.assertRaises(ValueError): sdlc.parse_selection(data, bad)

    def test_token_options_apply_and_undo(self):
        agents = self.root / 'AGENTS.md'; agents.write_text('# Mine\n\nKeep me.\n')
        settings = self.root / '.claude/settings.json'; settings.parent.mkdir()
        mine = {'permissions': {'deny': ['Read(./.env)'], 'allow': ['Bash(ls)']}, 'other': 1}
        settings.write_text(json.dumps(mine))
        _, missing = sdlc.apply_token_options(self.root, ['ignore-context', 'ast-grep'])
        first = (agents.read_text(encoding='utf-8'), settings.read_text(encoding='utf-8'))
        self.assertIn('Keep me.', first[0])
        self.assertIn('ast-grep', first[0])
        self.assertNotIn('compact', first[0])
        deny = json.loads(first[1])['permissions']['deny']
        self.assertIn('Read(./node_modules/**)', deny)
        self.assertEqual(deny.count('Read(./.env)'), 1)
        self.assertTrue(all(o['kind'] == 'external' for o in missing))
        self.assertEqual(sdlc.check_projections(self.root), [])
        sdlc.apply_token_options(self.root, ['ignore-context', 'ast-grep'])
        self.assertEqual(first, (agents.read_text(encoding='utf-8'), settings.read_text(encoding='utf-8')))
        sdlc.apply_token_options(self.root, [])
        self.assertEqual(json.loads(settings.read_text()), mine)
        self.assertEqual(agents.read_text().strip(), '# Mine\n\nKeep me.')

    def test_token_options_do_not_write_without_choice_or_on_bad_settings(self):
        before = (self.root / '.ai-sdlc/project.json').read_bytes()
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(sdlc.choose_token_options(self.root, stream=io.StringIO()), 0)
        self.assertIn('Chưa ghi gì', out.getvalue())
        settings = self.root / '.claude/settings.json'; settings.parent.mkdir(); settings.write_text('{bad')
        with self.assertRaises(ValueError): sdlc.apply_token_options(self.root, ['ignore-context'])
        self.assertEqual(before, (self.root / '.ai-sdlc/project.json').read_bytes())
        self.assertFalse((self.root / 'AGENTS.md').exists())

    def run_compact(self, code):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            result = sdlc.run_compact(self.root, [sys.executable, '-c', code])
        return result, out.getvalue()

    def test_run_compact_keeps_log_errors_and_exit_code(self):
        code, out = self.run_compact("for i in range(500): print('line', i)")
        self.assertEqual(code, 0)
        self.assertNotIn('line 100\n', out)
        self.assertIn('line 499', out)
        log = Path(re.search(r'log=(.*?); sha256', out).group(1))
        self.assertEqual(len(log.read_text().splitlines()), 500)
        self.assertEqual((log.parent / '.gitignore').read_text(), '*\n')
        code, out = self.run_compact("print('FAILED test_a'); [print('x', i) for i in range(300)]; raise SystemExit(3)")
        self.assertEqual(code, 3)
        self.assertIn('1: FAILED test_a', out)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(sdlc.run_compact(self.root, ['no-such-command-ai-sdlc']), 127)

    def test_finder_file_is_ignored(self):
        sdlc.generate(self.root)
        (self.root / 'generated/.DS_Store').write_bytes(b'x')
        self.assertEqual(sdlc.check_projections(self.root), [])


@unittest.skipUnless(shutil.which('git'), 'git is required')
class MetricsTests(unittest.TestCase):
    def test_counts_per_week_from_git_history(self):
        with tempfile.TemporaryDirectory() as tmp:
            def git(*args, date='2026-09-02T12:00:00'):
                env = dict(os.environ, GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)
                subprocess.run(['git', '-C', tmp, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid',
                                '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=none'] + list(args),
                               env=env, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

            git('init', '-b', 'trunk')
            git('commit', '--allow-empty', '-m', 'start')
            git('checkout', '-b', 'hotfix/login')
            git('commit', '--allow-empty', '-m', 'fix: login')
            git('checkout', 'trunk')
            git('merge', '--no-ff', '-m', "Merge branch 'hotfix/login'", 'hotfix/login')
            git('commit', '--allow-empty', '-m', 'Revert "start"')
            self.assertEqual(sdlc.delivery_metrics(tmp, '2026-09-01').split('\n'),
                             ['week,merges,hotfix_merges,reverts,fix_commits,revert_rate', '2026-W36,1,1,1,1,1.00'])
            with self.assertRaises(ValueError):
                sdlc.delivery_metrics(tmp, '--all')
            with self.assertRaises(ValueError):
                sdlc.delivery_metrics(tmp, '2026-09-01', '--all')


if __name__ == '__main__':
    unittest.main()
