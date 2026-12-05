import copy
import importlib.util
import json
from pathlib import Path
import shutil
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
        return {'schema_version': '1.0', 'example': True,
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
        self.assertEqual(sdlc.generate(self.root), 15)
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
        r = self.report(); r['findings'] = [{'severity': 'high', 'status': 'open'}]
        self.assertTrue(self.validate(r))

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


if __name__ == '__main__':
    unittest.main()
