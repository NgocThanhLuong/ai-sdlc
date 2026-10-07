"""Export the real read-only demo projection as a self-contained, offline console.
No operational credential, model call or mutation is included. Rebuild after UI changes.
"""
import json
from pathlib import Path
import secrets
import sys
from tempfile import TemporaryDirectory
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT))
from hub.demo import DemoHub,seed,PROJECT,PUBLIC_VIEW_TOKEN,DEMO_JS,DEMO_CSS
from hub.service import KINDS


def export(target):
 with TemporaryDirectory() as tmp:
  hub=seed(DemoHub(tmp+'/demo.db',ROOT,secrets.token_urlsafe(32)))
  actor=hub.authenticate(PUBLIC_VIEW_TOKEN)
  routes={'me':actor,'catalog':dict(processes=hub.processes,roles=hub.roles,catalog=hub.catalog,skills=hub.skills,tools=hub.tools,baseline_hash=hub.baseline_hash,runtime_controls=dict(require_sandbox=False,enforce_model_budget=False)), 'projects':hub.list(actor,'projects')}
  for kind in KINDS:
   records=hub.list(actor,kind,PROJECT)
   routes[kind+'?project='+PROJECT]=records
   for record in records:
    routes[kind+'/'+record['id']]=record
    if kind=='tasks':
     for suffix,method in [('context',hub.context),('trace',hub.trace)]:routes[kind+'/'+record['id']+'/'+suffix]=method(actor,record['id'])
    if kind=='role_runs':routes[kind+'/'+record['id']+'/context']=hub.role_context(actor,record['id'])
  routes['offline-search']=hub.search(actor,PROJECT,'minh họa',True,100)
 payload=json.dumps(routes,ensure_ascii=False).replace('<','\\u003c')
 script=(ROOT/'hub/static/app.js').read_text()
 start=script.index('async function api(');end=script.index('\nfunction toast(',start)
 replacement="""async function api(path,body){if(body!==undefined)throw Error('Bản xem offline chỉ đọc.');if(path.startsWith('search?')){const q=new URLSearchParams(path.split('?')[1]).get('q').toLowerCase();const results=offlineRoutes['offline-search'];return {...results,hits:results.hits.filter(x=>JSON.stringify(x).toLowerCase().includes(q))};}if(!(path in offlineRoutes))throw Error('Endpoint không có trong snapshot offline.');return structuredClone(offlineRoutes[path]);}"""
 script=script[:start]+replacement+script[end:]
 html=(ROOT/'hub/static/index.html').read_text().replace('<body>','<body data-demo="true">')
 html=html.replace('<link rel="stylesheet" href="/style.css">','<style>'+(ROOT/'hub/static/style.css').read_text()+DEMO_CSS+'</style>')
 html=html.replace('<script src="/app.js" defer></script>','')
 offline_js=DEMO_JS.replace('DEMO · Dữ liệu mô phỏng · Chỉ xem.','OFFLINE DEMO · Dữ liệu mô phỏng · Chỉ xem.').replace('Chưa chạy model hoặc deploy.','Snapshot giao diện, không kết nối backend. Chưa chạy model hoặc deploy.')
 html=html.replace('</body>','<script>const offlineRoutes='+payload+';\n'+script+'\n'+offline_js+'</script></body>')
 target.write_text(html)
 return {'file':str(target),'bytes':target.stat().st_size,'scope':'synthetic offline read-only UI snapshot'}

if __name__=='__main__':print(json.dumps(export(ROOT/'docs/hub-demo.html')))
