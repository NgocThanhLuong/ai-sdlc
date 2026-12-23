"""Feedback ledger `.ai-sdlc/feedback/FB-<n>.json` (docs/design/ai-sdlc-feedback.md)."""
import re

from .guard import agent_environment
from .scan import scan_text
from .util import AiSdlcError, parse_date, read_json, today, write_json

CATEGORIES = ('wrong-output', 'process-violation', 'misunderstood-requirement', 'docs-quality', 'tooling',
              'experience', 'suggestion')
STATUSES = ('New', 'Triaged', 'Planned', 'Fixing', 'Verifying', 'Closed', 'Duplicate', 'Rejected', 'Deferred')
SEVERITIES = ('low', 'medium', 'high', 'critical')


def folder(instance):
    return instance.path('feedback')


def items(instance):
    d = folder(instance)
    out = []
    if d.is_dir():
        for path in sorted(d.glob('FB-*.json')):
            data = read_json(path, None)
            if isinstance(data, dict):
                out.append(data)
    return out


def next_id(instance):
    nums = [int(re.sub(r'\D', '', i.get('id', '0')) or 0) for i in items(instance)]
    return 'FB-%04d' % ((max(nums) + 1) if nums else 1)


def add(instance, summary, category='suggestion', source='user', quote=None, req=None, run_id=None,
        severity='medium', scope='project', affected=()):
    if category not in CATEGORIES:
        raise AiSdlcError('category must be one of ' + ', '.join(CATEGORIES))
    if severity not in SEVERITIES:
        raise AiSdlcError('severity must be one of ' + ', '.join(SEVERITIES))
    text = '\n'.join(filter(None, (summary, quote)))
    if any(f['severity'] == 'secret' for f in scan_text('feedback', text.splitlines(), pii=False)):
        raise AiSdlcError('Feedback text looks like it contains a credential; remove it (FB-03)')
    record = {'id': next_id(instance), 'date': today().isoformat(), 'source': source, 'tool': agent_environment(),
              'run_id': run_id, 'req_id': req, 'category': category, 'summary': summary, 'quote': quote,
              'affected': list(affected), 'severity': severity, 'scope': scope, 'status': 'New',
              'fix_refs': [], 'regression_refs': [], 'reviewed_by': None}
    write_json(folder(instance) / (record['id'] + '.json'), record)
    return record


def update(instance, fid, status=None, reviewed_by=None, fix_refs=(), regression_refs=(), reason=None, review_on=None,
           scope=None, severity=None):
    path = folder(instance) / (fid + '.json')
    record = read_json(path, None)
    if not record:
        raise AiSdlcError('No feedback %s' % fid)
    if status and status not in STATUSES:
        raise AiSdlcError('status must be one of ' + ', '.join(STATUSES))
    record['fix_refs'] = sorted(set(record.get('fix_refs', [])) | set(fix_refs))
    record['regression_refs'] = sorted(set(record.get('regression_refs', [])) | set(regression_refs))
    if reviewed_by:
        record['reviewed_by'] = reviewed_by
    if scope:
        record['scope'] = scope
    if severity:
        record['severity'] = severity
    if reason:
        record['reason'] = reason
    if review_on:
        record['review_on'] = review_on
    if status:
        record['status'] = status
    errors = validate(record)
    if errors:
        raise AiSdlcError('; '.join(errors))
    write_json(path, record)
    return record


def validate(record):
    errors = []
    if record.get('category') not in CATEGORIES:
        errors.append('%s: unknown category' % record.get('id'))
    if record.get('status') not in STATUSES:
        errors.append('%s: unknown status' % record.get('id'))
    if record.get('status') == 'Closed':
        for key in ('fix_refs', 'regression_refs'):
            if not record.get(key):
                errors.append('%s: Closed needs %s (FB-04)' % (record.get('id'), key))
        if not record.get('reviewed_by'):
            errors.append('%s: Closed needs reviewed_by (a person)' % record.get('id'))
    if record.get('status') in ('Duplicate', 'Rejected', 'Deferred') and not record.get('reason'):
        errors.append('%s: %s needs a reason' % (record.get('id'), record.get('status')))
    if record.get('status') == 'Deferred' and not parse_date(record.get('review_on')):
        errors.append('%s: Deferred needs review_on date' % record.get('id'))
    return errors


def promote_draft(record):
    """Issue text for the engine repo with project data removed. Sending is done by a person."""
    return '\n'.join(['Title: [feedback] %s' % record['category'], '',
                      'Category: %s' % record['category'], 'Severity: %s' % record['severity'],
                      'Affected: %s' % ', '.join(record.get('affected', [])), '',
                      'Summary (review and remove project details before sending):', record['summary']])
