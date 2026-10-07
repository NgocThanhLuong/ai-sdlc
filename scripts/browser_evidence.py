"""Preserve bounded synthetic screenshots in CI logs when artifact storage is unavailable.
Only browser_smoke's known fixture files are included; never reuse for operational captures.
"""
import base64
import hashlib
import json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]/'browser-evidence'
if (ROOT/'results.json').is_file():print('AI_SDLC_BROWSER_RESULTS '+(ROOT/'results.json').read_text().replace('\n',''))
for name in ['hub-overview-1280.png','hub-overview-390.png']:
 file=ROOT/name
 if not file.is_file():continue
 data=file.read_bytes()
 if len(data)>1000000:raise ValueError('Synthetic screenshot exceeds CI evidence size bound')
 print('AI_SDLC_SCREENSHOT_BEGIN '+name+' '+str(len(data))+' '+hashlib.sha256(data).hexdigest())
 payload=base64.b64encode(data).decode()
 for start in range(0,len(payload),12000):print('AI_SDLC_SCREENSHOT_CHUNK '+name+' '+payload[start:start+12000])
 print('AI_SDLC_SCREENSHOT_END '+name)
