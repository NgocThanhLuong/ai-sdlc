"""`ai-sdlc telemetry export`: send workflow events (evidence, converge) as OTLP/HTTP JSON logs to the
configured local collector. Off by default; only names, statuses and durations, redacted again before send."""
import json
import time
import urllib.error
import urllib.request

from .evidence import list_evidence
from .scan import RULES
from .util import AiSdlcError, read_json, write_json


def _redact(text):
    for _, pattern in RULES:
        text = pattern.sub('***redacted***', text)
    return text


def build_payload(instance, cfg, since=None):
    logs = []
    for record in list_evidence(instance):
        if since and (record.get('started_at') or '') <= since:
            continue
        attrs = {'ai_sdlc.kind': 'evidence', 'ai_sdlc.id': record['id'], 'ai_sdlc.status': record['status'],
                 'ai_sdlc.command_key': record.get('command_key') or '', 'ai_sdlc.req': record.get('req') or '',
                 'ai_sdlc.duration_s': record.get('duration_s') or 0, 'ai_sdlc.agent': (record.get('runner') or {}).get('agent') or ''}
        body = '%s %s exit=%s' % (record['id'], record['status'], record['exit_code'])
        logs.append({'timeUnixNano': str(int(time.time() * 1e9)), 'severityText': 'INFO',
                     'body': {'stringValue': _redact(body)},
                     'attributes': [{'key': k, 'value': ({'doubleValue': v} if isinstance(v, (int, float))
                                                         else {'stringValue': _redact(str(v))})} for k, v in attrs.items()]})
    return {'resourceLogs': [{'resource': {'attributes': [{'key': 'service.name', 'value': {'stringValue': 'ai-sdlc'}}]},
                              'scopeLogs': [{'scope': {'name': 'ai-sdlc'}, 'logRecords': logs}]}]}, len(logs)


def export(instance, cfg, dry_run=False):
    tel = cfg.get('telemetry', {})
    if not tel.get('enabled'):
        raise AiSdlcError('telemetry.enabled is false (default); enable it with `ai-sdlc optimize` first')
    state_path = instance.path('runs', 'telemetry-state.json')
    state = read_json(state_path, {}) or {}
    payload, count = build_payload(instance, cfg, state.get('last_exported'))
    if dry_run or not count:
        return count, payload
    url = tel.get('otlp_endpoint', 'http://localhost:4318').rstrip('/') + '/v1/logs'
    req = urllib.request.Request(url, data=json.dumps(payload).encode('utf-8'),
                                 headers={'Content-Type': 'application/json'}, method='POST')
    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            if resp.status >= 300:
                raise AiSdlcError('collector returned HTTP %s' % resp.status)
    except urllib.error.URLError as exc:
        raise AiSdlcError('cannot reach collector at %s: %s' % (url, exc))
    records = list_evidence(instance)
    state['last_exported'] = records[-1]['started_at'] if records else None
    write_json(state_path, state)
    return count, None
