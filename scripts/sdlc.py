#!/usr/bin/env python3
"""Offline definitions, projections and evidence-format validation. No AI execution."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys

DEFAULT_ROOT = Path(__file__).resolve().parents[1]
SOURCE_NAMES = ('catalog', 'workflows', 'project', 'context')


def read_json(path):
    return json.loads(Path(path).read_text(encoding='utf-8'))


def load_sources(root):
    return {name: read_json(Path(root) / '.ai-sdlc' / (name + '.json'))
            for name in SOURCE_NAMES}


def content_hash(value):
    raw = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(',', ':'))
    return hashlib.sha256(raw.encode('utf-8')).hexdigest()


def definition_errors(sources):
    errors = []
    catalog = sources['catalog']
    if catalog.get('schema_version') != '1.0':
        errors.append('Unsupported catalog schema_version')
    impacts = set(catalog.get('impact_types', []))
    common = catalog.get('common', [])
    profiles = catalog.get('profiles', [])
    all_ids = set()
    for c in common + [c for p in profiles for c in p.get('criteria', [])]:
        cid = c.get('id')
        if not isinstance(cid, str) or not cid or cid in all_ids:
            errors.append('Invalid/duplicate criterion id: ' + str(cid))
        all_ids.add(cid)
        if c.get('gate') not in {'G%02d' % i for i in range(1, 13)}:
            errors.append('Unknown gate for ' + str(cid))
        if c.get('when') not in impacts | {'always'}:
            errors.append('Unknown applicability for ' + str(cid))
        for key in ('title', 'requirement'):
            if not isinstance(c.get(key), str) or not c[key].strip():
                errors.append('Missing %s for %s' % (key, cid))
        if c.get('evidence_required') is not True:
            errors.append('Evidence obligation must be explicit for ' + str(cid))
    if {c.get('gate') for c in common} != {'G%02d' % i for i in range(1, 13)}:
        errors.append('Common catalog must cover all 12 gates')
    seen_profiles = set()
    for p in profiles:
        pid = p.get('id')
        if not isinstance(pid, str) or not re.fullmatch(r'[a-z0-9]+(?:-[a-z0-9]+)*', pid):
            errors.append('Unsafe/invalid profile id: ' + str(pid))
        if pid in seen_profiles:
            errors.append('Duplicate profile: ' + str(pid))
        seen_profiles.add(pid)
        if not p.get('criteria'):
            errors.append('Empty profile: ' + str(pid))
    workflows = sources['workflows'].get('workflows', [])
    workflow_ids = [w.get('id') for w in workflows]
    if len(workflow_ids) != len(set(workflow_ids)):
        errors.append('Duplicate workflow id')
    for workflow in workflows:
        wid = workflow.get('id', '')
        actor = workflow.get('actor')
        if actor not in ('ai', 'human'):
            errors.append('Invalid actor: ' + str(wid))
        if actor == 'ai' and not wid.endswith('-AI'):
            errors.append('AI workflow requires -AI suffix: ' + str(wid))
        if actor == 'human' and wid.endswith('-AI'):
            errors.append('Human workflow must not use -AI suffix: ' + str(wid))
        steps = workflow.get('steps', [])
        step_ids = [step.get('id') for step in steps]
        if not steps or len(step_ids) != len(set(step_ids)):
            errors.append('Empty/duplicate workflow steps: ' + str(wid))
        graph = {}
        for step in steps:
            deps = step.get('depends_on')
            if not isinstance(deps, list):
                errors.append('depends_on must be a list: ' + str(wid))
                deps = []
            if any(dep not in step_ids for dep in deps):
                errors.append('Missing dependency in ' + str(wid))
            if not step.get('output'):
                errors.append('Step output missing in ' + str(wid))
            if step.get('calls') and step['calls'] not in workflow_ids:
                errors.append('Unknown child workflow: ' + str(wid))
            graph[step.get('id')] = deps
        visiting, visited = set(), set()

        def visit(node):
            if node in visiting:
                return False
            if node in visited or node not in graph:
                return True
            visiting.add(node)
            if any(not visit(dep) for dep in graph[node]):
                return False
            visiting.remove(node)
            visited.add(node)
            return True

        if any(not visit(node) for node in graph):
            errors.append('Workflow cycle: ' + str(wid))
    context = sources['context']
    rules = context.get('rules', [])
    rule_ids = [rule.get('id') for rule in rules]
    if len(rule_ids) != len(set(rule_ids)):
        errors.append('Duplicate context rule IDs')
    for ac in context.get('acceptance', []):
        if ac.get('rule') not in rule_ids:
            errors.append('Unknown AC rule reference: ' + str(ac.get('id')))
    if context.get('status') == 'approved' and (
            not context.get('approval') or context.get('unknowns')):
        errors.append('Approved context needs approval and resolved unknowns')
    skill_ids = set()
    for skill in sources['workflows'].get('skills', []):
        sid = skill.get('id')
        host = skill.get('host_name', '')
        if not isinstance(sid, str) or not sid.endswith('-AI') or sid in skill_ids:
            errors.append('Invalid/duplicate AI skill ID')
        skill_ids.add(sid)
        if not re.fullmatch(r'[a-z0-9]+(?:-[a-z0-9]+)*-ai', host):
            errors.append('Skill host_name requires lowercase -ai suffix')
        if skill.get('relative_path') != '.ai-sdlc/skills/' + host + '/SKILL.md':
            errors.append('Skill path must match safe host name')
    return errors


def skill_file_errors(root, sources):
    errors = []
    for skill in sources['workflows'].get('skills', []):
        path = Path(root) / skill['relative_path']
        if not path.is_file():
            errors.append('Missing skill file: ' + skill['id'])
            continue
        body = path.read_text(encoding='utf-8')
        if not body.startswith('---\n') or '\nname: ' + skill['host_name'] + '\n' not in body:
            errors.append('Skill frontmatter mismatch: ' + skill['id'])
    return errors


def selected_criteria(sources, profile_ids):
    by_id = {p['id']: p for p in sources['catalog']['profiles']}
    if not profile_ids or len(set(profile_ids)) != len(profile_ids):
        raise ValueError('Choose one or more unique profiles')
    result = list(sources['catalog']['common'])
    for pid in profile_ids:
        if pid not in by_id:
            raise ValueError('Unknown profile: ' + pid)
        result.extend(by_id[pid]['criteria'])
    return result


def table_cell(text):
    return str(text).replace('|', '\\|').replace('\n', '<br>')


def projection_files(sources):
    errors = definition_errors(sources)
    if errors:
        raise ValueError('\n'.join(errors))
    sha = content_hash(sources)
    files = {}
    for profile in sources['catalog']['profiles']:
        pid = profile['id']
        criteria = selected_criteria(sources, [pid])
        ai = {'schema_version': '1.0', 'source_hash': sha,
              'source_revision': sources['catalog']['revision'], 'profile': pid,
              'policy_status': sources['catalog']['status'],
              'statuses': ['Pass', 'Fail', 'NotRun', 'N/A'],
              'instructions': ['Read spec/ADR at exact revision before review.',
                               'N/A requires reason and inapplicability.',
                               'Pass needs evidence references at expected commit.',
                               'Do not invent tool output or human approval.',
                               'This contract does not run tests or authorize merge.'],
              'criteria': criteria}
        files['ai/' + pid + '-AI.json'] = json.dumps(ai, ensure_ascii=False, indent=2) + '\n'
        lines = ['# PR Checklist — ' + profile['title'], '',
                 'Generated from canonical sources. Source hash: `' + sha + '`.',
                 'Policy status: proposed. Configure and approve project policy before live use.', '',
                 '## Change and evidence', '',
                 '- Type / ticket / incident:', '- Requirement/AC IDs + spec revision:',
                 '- Exact commit + context revision:', '- Before / expected / after:',
                 '- Root cause + reproduction, for bugfix:', '- Impact surfaces:',
                 '- Design/ADR refs + architecture reviewer when needed:',
                 '- Test/check commands, counts and evidence refs:',
                 '- Docs/debt updates:', '- Rollout/recovery + monitor owner:', '',
                 '## Common and stack criteria', '',
                 'Pass needs evidence; NotRun is blocking for applicable criteria.',
                 'For N/A write reason. Always criteria cannot be N/A.', '',
                 '| ID | Gate / criterion | Review obligation | When | Status | Evidence / reason |',
                 '|---|---|---|---|---|---|']
        for c in criteria:
            lines.append('| %s | %s | %s | %s | | |' % (
                c['id'], table_cell(c['gate'] + ' — ' + c['title']),
                table_cell(c['requirement']), c['when']))
        lines += ['', '## Reviewer confirmation', '',
                  '- Independent reviewer / review commit:',
                  '- Blocking findings resolved:', '- Exceptions link / approver / expiry:',
                  '- AI handoff status + run ID + residual risks:',
                  '- Merge approval follows platform policy; this form does not grant approval.', '']
        files['pr/' + pid + '.md'] = '\n'.join(lines)
    context = sources['context']
    ai_context = {'source_hash': sha, 'context': context,
                  'ready_for_implementation': context.get('status') == 'approved'
                  and not context.get('unknowns') and bool(context.get('approval'))}
    files['context/context-AI.json'] = json.dumps(ai_context, ensure_ascii=False, indent=2) + '\n'
    human = ['# ' + context['title'], '', 'Source hash: `' + sha + '`.',
             'Status: ' + context['status'] + '; revision: ' + context['revision'], '',
             '## Purpose', '', context['purpose'], '', '## Business rules', '']
    human += ['- ' + r['id'] + ': ' + r['text'] for r in context['rules']]
    human += ['', '## Acceptance', '']
    human += ['- ' + ac['id'] + ': ' + ac['expected'] for ac in context['acceptance']]
    human += ['', '## Unknowns — resolve before implementation', '']
    human += ['- ' + item for item in context['unknowns']]
    human += ['', 'This example does not invent missing HTTP/error or duplicate-request rules.', '']
    files['context/overview.md'] = '\n'.join(human)
    files['manifest.json'] = json.dumps({'source_hash': sha,
        'files': {path: hashlib.sha256(body.encode()).hexdigest()
                  for path, body in sorted(files.items())}}, indent=2) + '\n'
    return files


def generate(root):
    files = projection_files(load_sources(root))
    for rel, body in files.items():
        target = Path(root) / 'generated' / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(body, encoding='utf-8')
    return len(files)


def check_projections(root):
    errors = []
    expected = projection_files(load_sources(root))
    generated = Path(root) / 'generated'
    for rel, body in expected.items():
        path = generated / rel
        if not path.is_file() or path.read_text(encoding='utf-8') != body:
            errors.append('Stale/missing/edited projection: ' + rel)
    if generated.exists():
        for path in generated.rglob('*'):
            if path.is_file() and path.relative_to(generated).as_posix() not in expected:
                errors.append('Unexpected generated file: ' + str(path.relative_to(generated)))
    return errors


def validate_review(root, report, commit, context_revision, profiles, allow_example=False):
    sources = load_sources(root)
    errors = definition_errors(sources)
    if errors:
        return errors
    required_fields = {'schema_version', 'commit', 'context_revision', 'source_hash',
                       'profiles', 'impacts', 'results', 'verification_runs', 'findings'}
    if required_fields - set(report):
        errors.append('Required report fields missing')
    example_allowed = allow_example and report.get('example') is True
    if report.get('schema_version') != '1.0':
        errors.append('Unsupported report schema')
    if report.get('example') and not example_allowed:
        errors.append('Example reports cannot approve live work')
    if not example_allowed:
        if sources['project'].get('status') != 'configured':
            errors.append('Project must be configured before live validation')
        ctx = sources['context']
        if ctx.get('status') != 'approved' or not ctx.get('approval') or ctx.get('unknowns'):
            errors.append('Live context must be approved with unknowns resolved')
    if not commit or report.get('commit') != commit:
        errors.append('Report commit mismatch')
    if report.get('context_revision') != context_revision or context_revision != sources['context']['revision']:
        errors.append('Context revision mismatch')
    if report.get('source_hash') != content_hash(sources):
        errors.append('Source hash mismatch')
    if report.get('profiles') != profiles:
        errors.append('Profiles must match trusted expected profiles')
    runs = report.get('verification_runs')
    if not isinstance(runs, list) or any(not isinstance(run, dict) for run in runs):
        errors.append('verification_runs must be a list of objects')
        runs = []
    kinds = set()
    for run in runs:
        kinds.add(run.get('kind'))
        if run.get('commit') != commit or not isinstance(run.get('command'), str) or not run['command'].strip():
            errors.append('Verification run needs expected commit and command')
        if run.get('status') != 'Pass' or type(run.get('exit_code')) is not int or run['exit_code'] != 0:
            errors.append('Verification run did not pass')
        if not run.get('evidence_ref'):
            errors.append('Verification run evidence missing')
        if run.get('kind') in ('unit', 'integration', 'contract'):
            counts = [run.get(k) for k in ('discovered', 'executed', 'skipped', 'failed')]
            if any(type(n) is not int or n < 0 for n in counts):
                errors.append('Invalid test counts')
            elif counts[0] < 1 or counts[1] < 1 or counts[3] != 0 or counts[0] != counts[1] + counts[2]:
                errors.append('Tests missing, failed or inconsistent')
            elif counts[2] and not run.get('skip_reason'):
                errors.append('Skipped tests need reason')
    if not {'build', 'unit'} <= kinds:
        errors.append('Backend code PR requires build and unit verification runs')
    criteria = selected_criteria(sources, profiles)
    required_ids = {c['id'] for c in criteria}
    results = report.get('results')
    if not isinstance(results, list):
        return errors + ['Results must be a list']
    if any(not isinstance(r, dict) for r in results):
        return errors + ['Each result must be an object']
    ids = [r.get('id') for r in results]
    if any(not isinstance(cid, str) for cid in ids):
        return errors + ['Result IDs must be strings']
    if len(ids) != len(set(ids)):
        errors.append('Duplicate result IDs')
    if set(ids) != required_ids:
        errors.append('Missing or unknown criterion IDs')
    impacts = report.get('impacts')
    if not isinstance(impacts, list) or any(not isinstance(i, str) for i in impacts):
        return errors + ['Impacts must be a list of strings']
    if set(impacts) - set(sources['catalog']['impact_types']):
        errors.append('Unknown impact surfaces')
    by_id = {r['id']: r for r in results}
    for c in criteria:
        result = by_id.get(c['id'])
        if result is None:
            continue
        applicable = c['when'] == 'always' or c['when'] in impacts
        status = result.get('status')
        if status not in ('Pass', 'Fail', 'NotRun', 'N/A'):
            errors.append('Invalid status: ' + c['id'])
        elif status == 'N/A':
            if applicable or not isinstance(result.get('reason'), str) or not result['reason'].strip():
                errors.append('Invalid N/A: ' + c['id'])
        elif status in ('Fail', 'NotRun'):
            errors.append('Unresolved result: ' + c['id'])
        elif status == 'Pass':
            refs = result.get('evidence_refs')
            if not isinstance(refs, list) or not refs or any(not isinstance(r, str) or not r.strip() for r in refs):
                errors.append('Evidence missing: ' + c['id'])
            if result.get('evidence_commit') != commit:
                errors.append('Evidence commit mismatch: ' + c['id'])
    findings = report.get('findings', [])
    if not isinstance(findings, list) or any(not isinstance(f, dict) for f in findings):
        errors.append('Findings must be a list of objects')
    else:
        for finding in findings:
            if finding.get('severity') not in ('critical', 'high', 'medium', 'low') or finding.get('status') not in ('open', 'resolved'):
                errors.append('Invalid finding classification')
            elif finding['severity'] in ('critical', 'high') and finding['status'] != 'resolved':
                errors.append('Unresolved blocking finding')
    return errors


def validate_debt(ledger):
    errors = []
    allowed = {'Detected', 'Triaged', 'Planned', 'Remediating', 'Verifying',
               'Reviewed', 'Closed', 'Deferred', 'AcceptedRisk', 'Blocked'}
    ids = set()
    for item in ledger.get('items', []):
        did = item.get('id')
        if not did or did in ids:
            errors.append('Invalid/duplicate debt id')
        ids.add(did)
        for key in ('title', 'owner', 'acceptance'):
            if not isinstance(item.get(key), str) or not item[key].strip():
                errors.append('Debt missing ' + key + ': ' + str(did))
        if item.get('status') not in allowed:
            errors.append('Invalid debt status: ' + str(did))
        if not item.get('source_refs'):
            errors.append('Debt source missing: ' + str(did))
        if item.get('status') == 'Closed' and (
                not item.get('closure_evidence') or not item.get('reviewed_by')):
            errors.append('Closed debt needs evidence and reviewer: ' + str(did))
        if item.get('status') in ('Deferred', 'AcceptedRisk') and (
                not item.get('reason') or not item.get('review_date')):
            errors.append('Deferred/accepted debt needs reason and review date: ' + str(did))
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=DEFAULT_ROOT)
    sub = parser.add_subparsers(dest='command', required=True)
    for name in ('generate', 'check', 'check-definitions'):
        sub.add_parser(name)
    review = sub.add_parser('validate-review')
    review.add_argument('report', type=Path)
    review.add_argument('--commit', required=True)
    review.add_argument('--context-revision', required=True)
    review.add_argument('--profiles', nargs='+', required=True)
    review.add_argument('--allow-example', action='store_true', help='Demonstration only; never a CI merge gate')
    debt = sub.add_parser('validate-debt')
    debt.add_argument('ledger', type=Path)
    args = parser.parse_args()
    try:
        if args.command == 'generate':
            print('Generated %d files' % generate(args.root))
            return 0
        if args.command == 'check':
            errors = check_projections(args.root)
        elif args.command == 'check-definitions':
            sources = load_sources(args.root)
            errors = definition_errors(sources)
            if not errors:
                errors.extend(skill_file_errors(args.root, sources))
        elif args.command == 'validate-debt':
            errors = validate_debt(read_json(args.ledger))
        else:
            errors = validate_review(args.root, read_json(args.report), args.commit,
                args.context_revision, args.profiles, args.allow_example)
        for error in errors:
            print('FAIL: ' + error, file=sys.stderr)
        if not errors:
            print('PASS: structure/policy checks only; evidence authenticity and behavior require trusted runners/review.')
        return 1 if errors else 0
    except (OSError, ValueError, TypeError, KeyError, AttributeError) as exc:
        print('FAIL: malformed input or unavailable source: ' + str(exc), file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
