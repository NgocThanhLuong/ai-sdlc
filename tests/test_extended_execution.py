"""Actual role HTTP/subprocess/Git flow, domain behavior and workspace boundaries."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from urllib.parse import parse_qs, urlsplit
from unittest.mock import patch
from hub.service import Hub
from hub.server import make_server
from hub.worker import Client, git_head, execute
from hub.role_worker import RoleWorker
from hub.contracts import validate_contract, run_domain, architecture_probe
from hub.pool import Workspaces, FairQueue
from hub.sandbox import isolated_argv, run_command
from hub.connectors.github import GitHub

ROOT=Path(__file__).resolve().parents[1]


def repository(path):
    path.mkdir();(path/'src').mkdir();(path/'tests').mkdir()
    (path/'.gitignore').write_text('__pycache__/\n.hub/\n')
    (path/'src/calc.py').write_text('def add(a,b):\n    return a+b\n')
    (path/'tests/test_calc.py').write_text('import unittest\nfrom src.calc import add\nclass T(unittest.TestCase):\n def test_add(self):self.assertEqual(add(2,3),5)\n')
    for argv in [['git','init'],['git','config','user.name','Fixture'],['git','config','user.email','fixture@example.invalid'],['git','add','.'],['git','commit','-m','fixture baseline']]:
        subprocess.run(argv,cwd=path,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    return git_head(path)


class ExecutionTests(unittest.TestCase):
    def test_all_three_roles_use_actual_http_model_subprocess_and_qa_command(self):
        for role in ['BA-AI','SA-AI','QA-AI']:
            with self.subTest(role=role),tempfile.TemporaryDirectory() as tmp:
                base=Path(tmp);workspace=base/'repo';commit=repository(workspace)
                adapter=base/'adapter.py'
                adapter.write_text('import sys,json\np=json.load(sys.stdin)\nout={key:([] if key=="unknowns" else ["Fixture proposal"]) for key in p["step"]["required_outputs"]}\nprint(json.dumps({"summary":"Observed fixture adapter output", "evidence_refs":["fixture:role-adapter"],"output":out,"changes":[]}))\n')
                hub=Hub(base/'db',ROOT,'fixture-administrator-long-token')
                admin=hub.authenticate('fixture-administrator-long-token');hub.create_project(admin,{'id':'P','name':'Role execution fixture'})
                reviewer=hub.credential(admin,{'project_id':'P','subject':'reviewer','role':'reviewer'})
                reviewer_actor=hub.authenticate(reviewer['token'])
                a=hub.create(admin,'artifacts',{'id':'REQ','project_id':'P','type':'requirement','title':'Addition',
                                              'content':{'rule':'add returns sum','AC-1':'2+3=5'}})
                hub.action(reviewer_actor,'artifacts','REQ','approve',{'expected_revision':a['revision'],'reason':'Fixture requirement acceptance'})
                m=hub.create(admin,'members',{'id':'AI','project_id':'P','name':'Role fixture','role':'agent','specialty':role})
                hub.action(reviewer_actor,'members','AI','onboard',{'expected_revision':m['revision'],'artifact_ids':['REQ'],
                    'capabilities':['read_context','edit_scoped_files','unit','build'],'evidence_refs':['fixture:capability']})
                agent=hub.credential(admin,{'project_id':'P','subject':'AI','role':'agent'})
                runner=hub.credential(admin,{'project_id':'P','subject':'runner','role':'runner'})
                hub.create(reviewer_actor,'role_runs',{'id':'RUN','project_id':'P','title':'Execute fixture role','role':role,'commit':commit,'artifact_ids':['REQ']})
                server=make_server(hub,port=0);thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
                try:
                    url='http://127.0.0.1:'+str(server.server_port)
                    config={'model_adapter_argv':[sys.executable,str(adapter)],'allowed_paths':['src','tests'],
                            'commands':{'verify':{'argv':[sys.executable,'-m','unittest','discover','-s','tests','-v'],'counts_format':'unittest'}},
                            'evidence_directory':str(base/'evidence')}
                    result=RoleWorker(Client(url,agent['token']),Client(url,runner['token']),workspace,config).run('RUN')
                    self.assertEqual(result['status'],'ReadyForHumanReview')
                    if role=='QA-AI':
                        self.assertEqual(result['steps']['verify']['counts']['executed'],1)
                        self.assertEqual(result['steps']['verify']['status'],'Pass')
                        self.assertTrue(list((base/'evidence').glob('*.log')))
                    self.assertTrue(all(hub.get(admin,'artifacts',r['artifact_id'])['versions'][-1]['status']=='Draft'
                                        for r in result['steps'].values() if r.get('artifact_id')))
                finally:server.shutdown();server.server_close();thread.join()

    def test_domain_probe_observes_real_behavior_fail_before_pass_after(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);workspace=root/'repo';commit=repository(workspace)
            adapter=root/'adapter.py'
            adapter.write_text('import sys,json\nsys.path.insert(0,sys.argv[1])\nfrom src.calc import add\np=json.load(sys.stdin)["input"]\nprint(json.dumps({"result":add(p["a"],p["b"])}))\n')
            contract={'schema':'ai-sdlc-domain/1','cases':[{'id':'SUM','input':{'a':2,'b':3},'expected':{'result':5},'ac_refs':['AC-1']}]}
            argv=[sys.executable,'-B',str(adapter),str(workspace)]
            self.assertEqual(run_domain(contract,argv,workspace,commit)['failed'],0)
            (workspace/'src/calc.py').write_text('def add(a,b):\n    return a-b\n')
            subprocess.run(['git','add','src/calc.py'],cwd=workspace,check=True)
            subprocess.run(['git','commit','-m','fixture faulty version'],cwd=workspace,check=True,stdout=subprocess.DEVNULL)
            faulty=git_head(workspace)
            self.assertEqual(run_domain(contract,argv,workspace,faulty)['failed'],1)
            with self.assertRaises(ValueError):validate_contract({'schema':'ai-sdlc-domain/1','cases':[]})

    def test_architecture_probe_finds_java_and_python_coupling_and_rejects_zero_scope(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'src').mkdir()
            (root/'src/Module.java').write_text('import payroll.Private;\nclass Module {}')
            (root/'src/module.py').write_text('from payroll.private import balance\n')
            rules=[{'id':'BOUNDARY','source':'src','forbidden_import_prefixes':['payroll']}]
            result=architecture_probe(root,rules)
            self.assertEqual(result['inspected_files'],2);self.assertEqual(len(result['violations']),2)
            (root/'empty').mkdir()
            with self.assertRaises(ValueError):architecture_probe(root,[{**rules[0],'source':'empty'}])
            with self.assertRaises(ValueError):architecture_probe(root,[{**rules[0],'source':'../'}])

    def test_workspaces_pin_commit_and_preserve_dirty_recovery(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);source=root/'repo';commit=repository(source)
            manager=Workspaces(root/'workspaces');path=manager.prepare(source,'TASK',commit)
            self.assertEqual(git_head(path),commit)
            (path/'src/calc.py').write_text('dirty recovery state')
            with self.assertRaises(RuntimeError):manager.prepare(source,'TASK',commit)
            self.assertEqual((path/'src/calc.py').read_text(),'dirty recovery state')
            with self.assertRaises(ValueError):manager.prepare(source,'../outside',commit)

    def test_fair_queue_rotates_projects_and_oldest_task_first(self):
        queue=FairQueue(['A','B','C']);available={key:[{'id':key+'2','created_at':2},{'id':key+'1','created_at':1}] for key in ['A','B','C']}
        selected=[queue.select(available,1)[0] for _ in range(3)]
        self.assertEqual([p for p,t in selected],['A','B','C'])
        self.assertTrue(all(t['id'].endswith('1') for p,t in selected))

    def test_sandbox_is_nonroot_network_denied_and_never_forwards_credentials(self):
        with tempfile.TemporaryDirectory() as tmp:
            argv=isolated_argv('registry.example.invalid/runner@sha256:'+'a'*64,tmp,'fixture',['python','-m','unittest'],uid=10001)
            self.assertIn('none',argv);self.assertIn('--read-only',argv)
            self.assertNotIn('/run/secrets',' '.join(argv));self.assertNotIn('docker.sock',' '.join(argv))
            with self.assertRaises(ValueError):isolated_argv('runner:latest',tmp,'fixture',['test'],uid=10001)
            with self.assertRaises(ValueError):isolated_argv('runner@sha256:'+'a'*64,tmp,'fixture',['test'],uid=0)
            workspace=Path(tmp)/'repo';repository(workspace)
            def sandbox_execute(argv,*args,**kwargs):
                if argv[0]=='docker':raise FileNotFoundError('docker unavailable')
                return execute(argv,*args,**kwargs)
            with patch('hub.sandbox.isolated_argv',return_value=['docker','fixture']),patch('hub.sandbox.execute',side_effect=sandbox_execute):
                with self.assertRaises(FileNotFoundError):run_command({'argv':['test']},workspace,{'require_sandbox':True,'runner_image':'reviewed'})

    def test_github_pagination_reads_all_pages_and_cap_fails_explicitly(self):
        github=GitHub('fixture-token');calls=[]
        def get(path):
            calls.append(path)
            return [{'id':i} for i in range(100)] if parse_qs(urlsplit(path).query)['page']==['1'] else [{'id':100}]
        with patch.object(github,'get',side_effect=get):
            rows=list(github.pages('repos/example/project/issues?state=all'))
        self.assertEqual(len(rows),101);self.assertEqual(len(calls),2)
        with patch.object(github,'get',return_value=[{}]*100):
            with self.assertRaises(ValueError):list(github.pages('repos/example/project/issues',max_pages=1))


if __name__=='__main__':unittest.main()
