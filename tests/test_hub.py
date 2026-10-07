from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import tempfile
import threading
import time
import unittest
from unittest.mock import patch
import urllib.error
import urllib.request
from hub.service import Hub
from hub.store import DomainError
from hub.server import make_server
from hub.worker import apply_changes, parse_counts, scoped_path

ROOT=Path(__file__).resolve().parents[1]
SHA='a'*40

class HubTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.path=Path(self.temp.name)/'hub.sqlite3'
        self.token='local-test-credential-24-characters';self.hub=Hub(self.path,ROOT,self.token)
        self.admin=self.hub.authenticate(self.token)
        self.reviewer={'subject':'reviewer-1','role':'reviewer','project_id':'P1'}
        self.runner={'subject':'runner-1','role':'runner','project_id':'P1'}
        self.agent={'subject':'AI-1','role':'agent','project_id':'P1'}
        self.release={'subject':'release-1','role':'release','project_id':'P1'}
        self.hub.create_project(self.admin,{'id':'P1','name':'Pilot'})
        a=self.hub.create(self.admin,'artifacts',{'id':'REQ-1','project_id':'P1','type':'requirement',
            'title':'Requirement','content':{'rule':'Preserve balance'}})
        self.hub.action(self.reviewer,'artifacts','REQ-1','approve',{'expected_revision':a['revision'],'reason':'Rule reviewed'})
        m=self.hub.create(self.admin,'members',{'id':'AI-1','project_id':'P1','name':'Developer AI','role':'agent'})
        self.hub.action(self.reviewer,'members','AI-1','onboard',{'expected_revision':m['revision'],'artifact_ids':['REQ-1'],
            'capabilities':['read_context','edit_scoped_files','unit','build'],'evidence_refs':['capability-evaluation:1']})
        self.task_id='TASK-1';self.task=self.new_task(self.task_id);self.lease=None;self.verification_token=None

    def tearDown(self):self.temp.cleanup()

    def new_task(self,key):
        return self.hub.create(self.admin,'tasks',{'id':key,'project_id':'P1','title':'Scoped change',
            'type':'bugfix','commit':SHA,'artifact_ids':['REQ-1']})

    def current(self):return self.hub.get(self.admin,'tasks',self.task_id)

    def action(self,action,actor=None,**data):
        return self.hub.action(actor or self.agent,'tasks',self.task_id,action,
                {'expected_revision':self.current()['revision'],**data})

    def claim(self):
        result=self.action('claim');self.lease=result['lease_token'];return result

    def complete(self,step,status='Pass',actor=None,**extra):
        task=self.current();kind=next(s['kind'] for s in task['process']['steps'] if s['id']==step)
        actor=actor or (self.runner if kind=='command' else self.reviewer if kind=='review' else self.agent)
        values={'step_id':step,'status':status,'commit':task['commit'],'context_hash':task['context']['hash'],
            'summary':'Observed result','evidence_refs':['evidence:'+step],'lease_token':self.lease}
        if kind=='command' and status!='N/A':
            values.update(exit_code=0 if status=='Pass' else 1,command='trusted command',output_digest='b'*64)
            if step=='unit':values['counts']={'executed':4,'failed':0,'skipped':0}
        if kind=='review':values['gates']=[{'id':'G%02d'%i,'status':'Pass','evidence_refs':['review:G%02d'%i]} for i in range(1,13)]
        if kind=='command':
            if not task.get('inflight'):
                reservation=self.action('begin-verification',actor,step_id=step)
                self.verification_token=reservation['verification_token']
            values['verification_token']=self.verification_token
        if step=='production-assessment':values['criteria_results']=[{'id':c['id'],'status':'Pass','evidence_refs':['fixture:assessment']} for c in self.hub.criteria(['java-spring'])]
        values.update(extra);return self.action('complete',actor,**values)

    def until_review(self):
        self.claim()
        for s in ['analysis','plan','implement','impact','unit','integration','build','security']:self.complete(s)

    def accept_task(self):
        self.until_review();self.complete('production-assessment');self.complete('production-review')
        for s in ['alignment','documentation','handoff']:self.complete(s)
        return self.action('approve',self.reviewer,reason='Independent review passed')

    def test_verification_requires_running_unexpired_claim(self):
        self.claim()
        for step in ['analysis','plan','implement','impact']:self.complete(step)
        self.action('block',reason='Workspace requires recovery',lease_token=self.lease)
        with self.assertRaises(DomainError):self.action('begin-verification',self.runner,step_id='unit')
        self.claim()
        with self.hub.store.transaction() as db:
            task=self.hub.store.get(db,'tasks','TASK-1');task['lease_expires']=time.time()-1
            self.hub.store.save(db,'tasks',task,task['revision'])
        with self.assertRaises(DomainError):self.action('begin-verification',self.runner,step_id='unit')

    def test_promotion_rejects_reaccepted_different_task_revision(self):
        self.accept_task()
        release=self.hub.create(self.release,'releases',{'id':'REL-OLD','project_id':'P1','task_id':'TASK-1',
            'commit':SHA,'artifact_digest':'sha256:'+'b'*64,'config_refs':['cfg:1'],
            'recovery':'Verified recovery','evidence_refs':['deploy:DEV']})
        self.action('refresh',self.reviewer,commit='c'*40)
        self.accept_task()
        with self.assertRaises(DomainError):self.hub.action(self.release,'releases',release['id'],'promote',{
            'expected_revision':release['revision'],'environment':'STAGING','artifact_digest':release['artifact_digest'],
            'evidence_refs':['deploy:STAGING'],'previous_env_evidence':['deploy:DEV']})
        trace=self.hub.trace(self.admin,'TASK-1')
        self.assertEqual(trace['release_task_snapshots'][0]['commit'],SHA)

    def test_human_and_ai_context_share_source_with_distinct_views(self):
        result=self.hub.context(self.admin,'TASK-1')
        self.assertIn('REQ-1',result['human']);self.assertIn('Phiên bản 1',result['human'])
        self.assertIn('- rule: Preserve balance',result['human'])
        self.assertNotIn('"rule":',result['human'])
        self.assertEqual(result['AI']['context']['hash'],self.current()['context']['hash'])
        self.assertIn(self.current()['context']['hash'],result['human'])
        self.assertEqual(result['AI']['context']['artifacts'][0]['content'],{'rule':'Preserve balance'})

    def test_accepted_maintenance_advances_schedule_baseline(self):
        self.hub.create(self.admin,'schedules',{'id':'SCHED-1','project_id':'P1','title':'Review debt',
            'interval_seconds':60,'artifact_ids':['REQ-1'],'commit':SHA})
        created=self.hub.tick(self.runner,'P1')['created'][0]
        self.task_id=created
        self.claim()
        self.action('bind-commit',lease_token=self.lease,commit='d'*40)
        self.complete('analysis');self.complete('plan');self.complete('implement');self.complete('impact')
        for step in ['unit','integration','build','security','production-assessment','production-review',
                     'alignment','documentation','handoff']:self.complete(step)
        self.action('approve',self.reviewer,reason='Maintenance verified')
        self.assertEqual(self.hub.get(self.admin,'schedules','SCHED-1')['commit'],'d'*40)
        with patch('hub.service.time.time',return_value=time.time()+61):
            following=self.hub.tick(self.runner,'P1')['created'][0]
        self.assertEqual(self.hub.get(self.admin,'tasks',following)['commit'],'d'*40)

    def test_draft_unknowns_block_execution(self):
        a=self.hub.create(self.admin,'artifacts',{'id':'REQ-2','project_id':'P1','type':'requirement',
            'title':'Draft','content':{'rule':'Unknown'},'unknowns':['error contract']})
        with self.assertRaises(DomainError):self.hub.action(self.reviewer,'artifacts','REQ-2','approve',{'expected_revision':a['revision'],'reason':'review'})
        with self.assertRaises(DomainError):self.hub.create(self.admin,'tasks',{'id':'TASK-2','project_id':'P1','title':'Change','type':'enhance','commit':SHA,'artifact_ids':['REQ-2']})

    def test_scope_and_role_enforced(self):
        with self.assertRaises(DomainError) as e:self.hub.list({'subject':'other','role':'reviewer','project_id':'P2'},'tasks','P1')
        self.assertEqual(e.exception.status,403)
        with self.assertRaises(DomainError):self.hub.action(self.agent,'members','AI-1','onboard',{'expected_revision':2})
        self.hub.create_project(self.admin,{'id':'P2','name':'Other'})
        self.assertEqual([p['id'] for p in self.hub.list(self.agent,'projects')],['P1'])

    def test_credential_hash_and_revocation(self):
        credential=self.hub.credential(self.admin,{'project_id':'P1','subject':'AI-1','role':'agent'})
        self.assertEqual(self.hub.authenticate(credential['token'])['subject'],'AI-1')
        with self.hub.store.connect() as db:self.assertNotEqual(db.execute('SELECT token_hash FROM credentials').fetchone()['token_hash'],credential['token'])
        self.hub.revoke(self.admin,{'project_id':'P1','subject':'AI-1'})
        with self.assertRaises(DomainError):self.hub.authenticate(credential['token'])

    def test_duplicate_id_and_revision_conflict(self):
        with self.assertRaises(DomainError):self.new_task('TASK-1')
        self.claim()
        with self.assertRaises(DomainError) as e:self.hub.action(self.agent,'tasks','TASK-1','heartbeat',{'expected_revision':1,'lease_token':self.lease})
        self.assertEqual(e.exception.status,409)

    def test_concurrent_claim_one_winner(self):
        def claim():
            try:return self.hub.action(self.agent,'tasks','TASK-1','claim',{'expected_revision':1})
            except DomainError:return None
        with ThreadPoolExecutor(max_workers=2) as pool:results=list(pool.map(lambda _:claim(),range(2)))
        self.assertEqual(sum(r is not None for r in results),1);self.assertNotIn('lease_hash',self.current())

    def test_dependencies_and_lease(self):
        self.claim()
        with self.assertRaises(DomainError):self.complete('implement')
        with self.assertRaises(DomainError):self.complete('analysis',lease_token='wrong')
        self.complete('analysis')
        with self.assertRaises(DomainError):self.complete('analysis')

    def test_context_change_invalidates_and_retains_history(self):
        self.claim();self.complete('analysis');a=self.hub.get(self.admin,'artifacts','REQ-1')
        self.hub.action(self.agent,'artifacts','REQ-1','revise',{'expected_revision':a['revision'],'content':{'rule':'New rule'}})
        self.assertEqual(self.current()['status'],'Stale');self.assertEqual(self.hub.get(self.admin,'members','AI-1')['status'],'PendingOnboarding')
        with self.assertRaises(DomainError):self.complete('plan')
        old=self.hub.history(self.admin,'tasks','TASK-1',1)
        self.assertEqual(old['context']['artifacts'][0]['content']['rule'],'Preserve balance')

    def test_refresh_resets_evidence(self):
        self.claim();self.complete('analysis');self.action('block',reason='Need decision',lease_token=self.lease)
        self.action('refresh',self.reviewer);self.assertEqual(self.current()['steps'],{});self.assertEqual(self.current()['status'],'Ready')

    def test_ai_cannot_forge_runner_evidence(self):
        self.claim()
        for s in ['analysis','plan','implement','impact']:self.complete(s)
        with self.assertRaises(DomainError) as e:self.complete('unit',actor=self.agent)
        self.assertEqual(e.exception.status,403)

    def test_zero_tests_commit_mismatch_na_skips(self):
        self.claim()
        for s in ['analysis','plan','implement','impact']:self.complete(s)
        with self.assertRaises(DomainError):self.complete('unit',counts={'executed':0,'failed':0,'skipped':0})
        with self.assertRaises(DomainError):self.complete('unit',commit='b'*40)
        with self.assertRaises(DomainError):self.complete('unit',status='N/A',reason='Skip')
        with self.assertRaises(DomainError):self.complete('unit',counts={'executed':3,'failed':0,'skipped':1})

    def test_failure_stops_dependencies(self):
        self.claim()
        for s in ['analysis','plan','implement','impact']:self.complete(s)
        self.complete('unit',status='Fail',counts={'executed':3,'failed':1,'skipped':0});self.assertEqual(self.current()['status'],'Failed')
        with self.assertRaises(DomainError):self.complete('integration')

    def test_production_review_all_gates_and_independent_human(self):
        self.until_review();self.complete('production-assessment')
        with self.assertRaises(DomainError):self.complete('production-review',actor=self.agent)
        with self.assertRaises(DomainError):self.complete('production-review',gates=[])
        gates=[{'id':'G%02d'%i,'status':'Pass','evidence_refs':['report']} for i in range(1,13)];gates[0].update(status='N/A',reason='irrelevant')
        with self.assertRaises(DomainError):self.complete('production-review',gates=gates)
        self.complete('production-review')

    def test_handoff_then_independent_acceptance(self):
        self.until_review();self.complete('production-assessment');self.complete('production-review')
        with self.assertRaises(DomainError):self.action('approve',self.reviewer,reason='Review')
        for s in ['alignment','documentation','handoff']:self.complete(s)
        self.assertEqual(self.current()['status'],'ReadyForHumanReview')
        with self.assertRaises(DomainError):self.action('approve',self.admin,reason='Self review')
        with self.assertRaises(DomainError):self.action('approve',self.agent,reason='AI review')
        self.action('approve',self.reviewer,reason='Accepted');self.assertEqual(self.current()['status'],'Accepted')

    def test_expired_lease_and_restart(self):
        self.claim()
        with self.hub.store.transaction() as db:
            task=self.hub.store.get(db,'tasks','TASK-1');task['lease_expires']=time.time()-1;self.hub.store.save(db,'tasks',task,task['revision'])
        with self.assertRaises(DomainError):self.action('heartbeat',lease_token=self.lease)
        restarted=Hub(self.path,ROOT,self.token);self.assertEqual(restarted.get(self.admin,'tasks','TASK-1')['commit'],SHA)
        self.assertTrue(restarted.audit(self.admin,'P1','TASK-1'))

    def test_maintenance_deduplicates(self):
        self.hub.create(self.admin,'schedules',{'id':'MAINT','project_id':'P1','title':'Maintenance','artifact_ids':['REQ-1'],'commit':SHA,'interval_seconds':60})
        self.assertEqual(len(self.hub.tick(self.runner,'P1')['created']),1);self.assertEqual(self.hub.tick(self.runner,'P1')['created'],[])

    def test_release_promotion_and_historical_trace(self):
        accepted=self.accept_task()
        r=self.hub.create(self.release,'releases',{'id':'REL-1','project_id':'P1','task_id':'TASK-1','commit':SHA,'artifact_digest':'sha256:'+'b'*64,'config_refs':['cfg:1'],'recovery':'Rollback with schema checks','evidence_refs':['deployment:DEV']})
        base={'expected_revision':r['revision'],'environment':'PROD','artifact_digest':r['artifact_digest'],'evidence_refs':['deployment'],'previous_env_evidence':['smoke']}
        with self.assertRaises(DomainError):self.hub.action(self.release,'releases',r['id'],'promote',base)
        base.update(environment='STAGING',artifact_digest='sha256:'+'c'*64)
        with self.assertRaises(DomainError):self.hub.action(self.release,'releases',r['id'],'promote',base)
        base['artifact_digest']=r['artifact_digest'];r=self.hub.action(self.release,'releases',r['id'],'promote',base)
        self.hub.action(self.release,'releases',r['id'],'promote',{**base,'expected_revision':r['revision'],'environment':'PROD'})
        self.hub.create(self.admin,'incidents',{'id':'INC-1','project_id':'P1','title':'Investigate','release_id':'REL-1','environment':'PROD','trace_id':'trace-1','evidence_refs':['otel:trace-1']})
        self.action('refresh',self.reviewer);trace=self.hub.trace(self.admin,'TASK-1')
        self.assertEqual(trace['release_task_snapshots'][0]['revision'],accepted['revision']);self.assertEqual(trace['release_task_snapshots'][0]['status'],'Accepted')
        self.assertEqual(trace['incidents'][0]['trace_id'],'trace-1')

    def test_debt_closure_requires_accepted_task(self):
        debt=self.hub.create(self.agent,'debt',{'id':'DEBT-1','project_id':'P1','title':'Debt','risk':'Medium','owner':'team','acceptance':'Upgrade validated','source_refs':['scan:1']})
        for status in ['Triaged','Planned','Remediating','Verifying']:debt=self.hub.action(self.agent,'debt','DEBT-1','transition',{'expected_revision':debt['revision'],'status':status,'task_id':'TASK-1'})
        with self.assertRaises(DomainError):self.hub.action(self.reviewer,'debt','DEBT-1','transition',{'expected_revision':debt['revision'],'status':'Reviewed','evidence_refs':['scan:fixed']})
        self.accept_task()
        for status in ['Reviewed','Closed']:debt=self.hub.action(self.reviewer,'debt','DEBT-1','transition',{'expected_revision':debt['revision'],'status':status,'evidence_refs':['scan:fixed']})
        self.assertEqual(debt['status'],'Closed')

    def test_patch_scope_and_validation_before_write(self):
        workspace=Path(self.temp.name)/'workspace';(workspace/'src').mkdir(parents=True)
        with self.assertRaises(ValueError):apply_changes(workspace,[{'path':'src/a.py','content':'safe'},{'path':'../escaped.py','content':'unsafe'}],['src'])
        self.assertFalse((workspace/'src/a.py').exists());(workspace/'src/link').symlink_to(workspace/'src',target_is_directory=True)
        with self.assertRaises(ValueError):scoped_path(workspace,'src/link/a.py',['src'])
        with self.assertRaises(ValueError):scoped_path(workspace,'.git/config',['src'])

    def test_observed_test_counts(self):
        self.assertEqual(parse_counts('Ran 4 tests in 0.02s\nOK (skipped=1)',self.temp.name,{'counts_format':'unittest'}),{'executed':3,'failed':0,'skipped':1})
        with self.assertRaises(ValueError):parse_counts('OK',self.temp.name,{'counts_format':'unittest'})
        p=Path(self.temp.name)/'report.xml';p.write_text('<testsuite tests="3" failures="1" skipped="1"/>')
        self.assertEqual(parse_counts('',self.temp.name,{'counts_format':'junit','reports':'*.xml'})['executed'],2)

    def test_interrupted_verification_requires_explicit_recovery(self):
        self.claim()
        for step in ['analysis','plan','implement','impact']:self.complete(step)
        reservation=self.action('begin-verification',self.runner,step_id='unit')
        self.assertNotIn('verification_hash',reservation['inflight'])
        with self.assertRaises(DomainError):self.action('begin-verification',self.runner,step_id='unit')
        with self.assertRaises(DomainError):self.action('refresh',self.reviewer)
        self.action('resolve-verification',self.reviewer,reason='Confirmed runner process stopped; output unavailable')
        self.action('refresh',self.reviewer);self.assertEqual(self.current()['status'],'Ready')

    def test_http_boundary(self):
        server=make_server(self.hub,port=0);thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
        url='http://127.0.0.1:'+str(server.server_port)
        def request(path,data=None,token=None,origin=None):
            headers={'Content-Type':'application/json'}
            if token:headers['Authorization']='Bearer '+token
            if origin:headers['Origin']=origin
            r=urllib.request.Request(url+path,headers=headers,data=None if data is None else json.dumps(data).encode())
            with urllib.request.urlopen(r,timeout=5) as response:return response.status,json.load(response)
        try:
            with self.assertRaises(urllib.error.HTTPError) as e:request('/api/projects')
            self.assertEqual(e.exception.code,401);self.assertEqual(request('/healthz')[1]['status'],'ok')
            self.assertEqual(request('/api/projects',token=self.token)[1][0]['id'],'P1')
            with self.assertRaises(urllib.error.HTTPError) as e:request('/api/projects',{'id':'P2','name':'Other'},self.token,'https://attacker.example')
            self.assertEqual(e.exception.code,403)
            with self.assertRaises(urllib.error.HTTPError) as e:request('/api/tasks',[],self.token)
            self.assertEqual(e.exception.code,400)
        finally:server.shutdown();server.server_close();thread.join()

if __name__=='__main__':unittest.main()
