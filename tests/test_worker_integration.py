"""Real HTTP, subprocess, scoped code patch, Git commit, tests and review checkpoint.
The model adapter is a deterministic test fixture; no live LLM capability is asserted.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest

from hub.service import Hub
from hub.server import make_server
from hub.worker import Client, Worker, child_env, execute

ROOT=Path(__file__).resolve().parents[1]

class WorkerIntegrationTests(unittest.TestCase):
    def test_real_patch_commit_tests_review_and_resume(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace=Path(tmp)/'repo';workspace.mkdir()
            (workspace/'src').mkdir();(workspace/'tests').mkdir()
            (workspace/'.gitignore').write_text('__pycache__/\n.hub/\n')
            (workspace/'src/calc.py').write_text('def add(a,b):\n    return a-b\n')
            (workspace/'tests/test_calc.py').write_text('import unittest\nfrom src.calc import add\nclass T(unittest.TestCase):\n def test_add(self):self.assertEqual(add(2,3),5)\n')
            for argv in [['git','init'],['git','config','user.name','Worker Fixture'],['git','config','user.email','fixture@example.invalid'],['git','add','.'],['git','commit','-m','baseline']]:
                subprocess.run(argv,cwd=workspace,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            sha=subprocess.check_output(['git','rev-parse','HEAD'],cwd=workspace,text=True).strip()
            adapter=Path(tmp)/'adapter.py'
            adapter.write_text('import sys,json\np=json.load(sys.stdin)\nr={"summary":"Fixture report for "+p["step"]["id"],"evidence_refs":["fixture-report:"+p["step"]["id"]],"changes":[]}\nif p["step"]["id"]=="implement":r["changes"]=[{"path":"src/calc.py","content":"def add(a,b):\\n    return a+b\\n"}]\nif p["step"]["id"]=="production-assessment":r["criteria_results"]=[{"id":c["id"],"status":"Pass","evidence_refs":["fixture:assessment"]} for c in p["context"]["review_criteria"]]\nprint(json.dumps(r))\n')
            token='integration-test-admin-credential-long';hub=Hub(Path(tmp)/'db.sqlite3',ROOT,token)
            admin=hub.authenticate(token);hub.create_project(admin,{'id':'P1','name':'Integration fixture'})
            a=hub.create(admin,'artifacts',{'id':'REQ','project_id':'P1','type':'requirement','title':'Arithmetic','content':{'rule':'add returns sum'}})
            reviewer_cred=hub.credential(admin,{'project_id':'P1','subject':'reviewer','role':'reviewer'});reviewer=hub.authenticate(reviewer_cred['token'])
            hub.action(reviewer,'artifacts','REQ','approve',{'expected_revision':a['revision'],'reason':'Fixture acceptance'})
            m=hub.create(admin,'members',{'id':'AI','project_id':'P1','name':'Fixture AI','role':'agent'})
            hub.action(reviewer,'members','AI','onboard',{'expected_revision':m['revision'],'artifact_ids':['REQ'],'capabilities':['read_context','edit_scoped_files','unit','build'],'evidence_refs':['fixture:capability']})
            task=hub.create(admin,'tasks',{'id':'TASK','project_id':'P1','title':'Fix add','type':'bugfix','commit':sha,'artifact_ids':['REQ']})
            ac=hub.credential(admin,{'project_id':'P1','subject':'AI','role':'agent'});rc=hub.credential(admin,{'project_id':'P1','subject':'runner','role':'runner'})
            server=make_server(hub,port=0);thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
            url='http://127.0.0.1:'+str(server.server_port)
            config={'model_adapter_argv':['python3',str(adapter)],'allowed_paths':['src','tests'],
                'commands':{'unit':{'argv':['python3','-m','unittest','discover','-s','tests','-v'],'counts_format':'unittest'},
                            'build':{'argv':['python3','-m','compileall','-q','src']},
                            'security':{'argv':['python3','-c','import ast,pathlib; ast.parse(pathlib.Path("src/calc.py").read_text())']}},
                'integration_na_reason':'Pure arithmetic fixture has no external integrations',
                'evidence_directory':str(Path(tmp)/'evidence')}
            worker=Worker(Client(url,ac['token']),Client(url,rc['token']),workspace,config)
            try:
                result=worker.run('TASK')
                self.assertEqual(result['status'],'WaitingForReview')
                self.assertNotEqual(result['commit'],sha)
                self.assertEqual(result['steps']['unit']['counts']['executed'],1)
                self.assertEqual(result['steps']['unit']['status'],'Pass')
                self.assertEqual(result['steps']['integration']['status'],'N/A')
                self.assertEqual((workspace/'src/calc.py').read_text(),'def add(a,b):\n    return a+b\n')
                self.assertIsNone(result['inflight'])
                task=hub.get(admin,'tasks','TASK')
                gates=[{'id':'G%02d'%i,'status':'Pass','evidence_refs':['fixture:review']} for i in range(1,13)]
                hub.action(reviewer,'tasks','TASK','complete',{'expected_revision':task['revision'],'step_id':'production-review',
                    'status':'Pass','commit':task['commit'],'context_hash':task['context']['hash'],
                    'summary':'Fixture review','evidence_refs':['fixture:review'],'gates':gates})
                result=worker.run('TASK');self.assertEqual(result['status'],'ReadyForHumanReview')
                hub.action(reviewer,'tasks','TASK','approve',{'expected_revision':result['revision'],'reason':'Fixture accepted'})
                self.assertEqual(hub.get(admin,'tasks','TASK')['status'],'Accepted')
                logs=list((Path(tmp)/'evidence').glob('*.log'));self.assertEqual(len(logs),3)
            finally:server.shutdown();server.server_close();thread.join()

    def test_child_environment_excludes_hub_credentials(self):
        old=os.environ.get('AI_SDLC_RUNNER_TOKEN');os.environ['AI_SDLC_RUNNER_TOKEN']='must-not-inherit'
        try:
            self.assertNotIn('AI_SDLC_RUNNER_TOKEN',child_env())
            with self.assertRaises(ValueError):child_env(['AI_SDLC_RUNNER_TOKEN'])
        finally:
            if old is None:os.environ.pop('AI_SDLC_RUNNER_TOKEN',None)
            else:os.environ['AI_SDLC_RUNNER_TOKEN']=old

    def test_timeout_stops_child_process(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(subprocess.TimeoutExpired):execute(['python3','-c','import time;time.sleep(10)'],tmp,0.1)

if __name__=='__main__':unittest.main()
