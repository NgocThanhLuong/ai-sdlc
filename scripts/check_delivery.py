"""Structural completeness of delivery ledger and baseline trace, not semantic acceptance."""
import json
from pathlib import Path
import re
ROOT=Path(__file__).resolve().parents[1]
ledger=json.loads((ROOT/'.ai-sdlc/delivery.json').read_text())
trace=json.loads((ROOT/'.ai-sdlc/requirements-trace.json').read_text())
ids={t['id'] for t in ledger['tasks']}
assert len(ids)==len(ledger['tasks'])==20
for t in ledger['tasks']:
 assert t['implementation'] and t['acceptance'] and t['status']!='Pending',t['id']
 for path in t['implementation']+t['verification']:assert (ROOT/path).is_file(),path
 if t['status']=='BlockedExternal':assert t['dependencies'],t['id']
baseline=set(re.findall(r'\|\s*((?:KNOW|FLOW|SA|DOC|POST|REL|TRACE|MAINT|GOV|MEM|ACC)(?:-M)?-\d+)\s*\|',(ROOT/'docs/requirements-baseline.md').read_text()))
assert {r['id'] for r in trace['requirements']}==baseline
assert len(trace['requirements'])==len(baseline)
for r in trace['requirements']:assert set(r['delivery_tasks'])<=ids and r['delivery_tasks']
print(f'PASS: {len(ids)} delivery tasks, {len(baseline)} baseline requirement trace entries; structural coverage only.')
