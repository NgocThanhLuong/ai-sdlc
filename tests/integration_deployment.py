"""CI-only actual packaged Hub non-root/read-only demo smoke. Synthetic data only."""
import json
import subprocess
import time
import urllib.request

NAME='ai-sdlc-package-fixture'
IMAGE='ai-sdlc-package:fixture'

def command(argv):return subprocess.run(argv,check=True,capture_output=True,text=True)

def main():
 command(['docker','build','--tag',IMAGE,'.'])
 try:
  command(['docker','run','--detach','--name',NAME,'--read-only','--cap-drop','ALL','--security-opt','no-new-privileges:true','--tmpfs','/tmp:rw,nosuid,nodev,size=128m','--publish','127.0.0.1:8092:8080',IMAGE,'python','-m','hub.demo','--host','0.0.0.0','--port','8080'])
  ready=False
  for _ in range(100):
   try:
    with urllib.request.urlopen('http://127.0.0.1:8092/healthz',timeout=1):ready=True;break
   except OSError:time.sleep(.1)
  assert ready,'Packaged Hub did not become ready'
  request=urllib.request.Request('http://127.0.0.1:8092/api/role_runs?project=DEMO-PAYMENTS',headers={'Authorization':'Bearer public-synthetic-demo-view'})
  with urllib.request.urlopen(request,timeout=5) as response:runs=json.load(response)
  assert len(runs)==3 and all(r['status']=='Ready' for r in runs)
  user=command(['docker','exec',NAME,'id','-u']).stdout.strip()
  assert user=='10001',user
  print(json.dumps({'packaged_hub':'Pass','role_runs':3,'uid':user,'read_only':True,'data_scope':'synthetic demo'}))
 finally:subprocess.run(['docker','rm','--force',NAME],check=False,capture_output=True)

if __name__=='__main__':main()
