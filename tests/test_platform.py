"""Authoritative runtime/security invariants; fixture decisions are not live approvals."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import tempfile
import time
import unittest
from unittest.mock import patch
from hub.service import Hub
from hub.store import DomainError, Store
from hub.security import IntrospectionIdentity, RateLimiter, secret
from hub.provenance import sign, verify
from hub.backup import export_backup, restore_backup
from hub.connectors.github import GitHub

ROOT=Path(__file__).resolve().parents[1]
SHA='a'*40


class Fixture(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.root=Path(self.temp.name)
        self.hub=Hub(self.root/'db',ROOT,'fixture-administrator-token-long')
        self.admin=self.hub.authenticate('fixture-administrator-token-long')
        self.reviewer={'subject':'reviewer','role':'reviewer','project_id':'P'}
        self.agent={'subject':'AI','role':'agent','project_id':'P'}
        self.runner={'subject':'runner','role':'runner','project_id':'P'}
        self.integrator={'subject':'integrator','role':'integrator','project_id':'P'}
        self.hub.create_project(self.admin,{'id':'P','name':'Fixture','repository':'https://github.com/example/project'})
        a=self.hub.create(self.admin,'artifacts',{'id':'REQ','project_id':'P','type':'requirement','title':'Domain rule',
                                               'content':{'rules':['Preserve value'],'acceptance_criteria':['AC-1']}})
        self.hub.action(self.reviewer,'artifacts','REQ','approve',{'expected_revision':a['revision'],'reason':'Fixture business review'})

    def tearDown(self):self.temp.cleanup()

    def member(self, specialty='BA-AI'):
        m=self.hub.create(self.admin,'members',{'id':'AI','project_id':'P','name':'Fixture AI','role':'agent','specialty':specialty})
        self.hub.action(self.reviewer,'members','AI','onboard',{'expected_revision':m['revision'],'artifact_ids':['REQ'],
            'capabilities':['read_context','edit_scoped_files','unit','build'],'evidence_refs':['fixture:capability']})

    def role(self, specialty='BA-AI'):
        self.member(specialty)
        return self.hub.create(self.reviewer,'role_runs',{'id':'RUN','project_id':'P','title':'Role fixture',
                  'role':specialty,'artifact_ids':['REQ'],'commit':SHA})

    def role_action(self, action, actor=None, **values):
        run=self.hub.get(self.admin,'role_runs','RUN')
        return self.hub.action(actor or self.agent,'role_runs','RUN',action,{'expected_revision':run['revision'],**values})

    def accepted_task(self):
        """Explicit authoritative fixture; actual command execution has separate integration tests."""
        task=self.hub.create(self.reviewer,'tasks',{'id':'T','project_id':'P','title':'Fixture candidate','type':'bugfix','artifact_ids':['REQ'],'commit':SHA})
        task['status']='Accepted';task['claimant']='fixture-developer'
        task['steps']={'unit':{'status':'Pass','evidence_refs':['fixture:unit']}}
        with self.hub.store.transaction() as db:
            task=self.hub.store.save(db,'tasks',task,task['revision'])
        return task


class PlatformTests(Fixture):
    def test_ordered_role_outputs_are_draft_and_acceptance_is_independent(self):
        self.role();claim=self.role_action('claim');lease=claim['lease_token']
        with self.assertRaises(DomainError):self.role_action('complete',step_id='requirements',lease_token=lease,commit=SHA,context_hash=claim['context']['hash'])
        for step in claim['contract']['steps']:
            output={key:[] if key=='unknowns' else ['Fixture proposal'] for key in step['required_outputs']}
            run=self.role_action('complete',step_id=step['id'],lease_token=lease,commit=SHA,context_hash=claim['context']['hash'],
                                 summary='Fixture role report',output=output,evidence_refs=['fixture:role'])
        self.assertEqual(run['status'],'ReadyForHumanReview')
        artifact=self.hub.get(self.admin,'artifacts','RUN-requirements')
        self.assertEqual(artifact['versions'][-1]['status'],'Draft')
        with self.assertRaises(DomainError):self.role_action('approve',self.reviewer,reason='Self acceptance')
        other={'subject':'independent','role':'reviewer','project_id':'P'}
        self.assertEqual(self.role_action('approve',other,reason='Fixture independent review')['status'],'Accepted')
        self.assertEqual(self.hub.get(self.admin,'artifacts','RUN-requirements')['versions'][-1]['status'],'Draft')

    def test_role_snapshot_change_blocks_execution_and_context_views_share_hash(self):
        run=self.role();context=self.hub.role_context(self.admin,'RUN')
        self.assertIn(run['context']['hash'],context['human'])
        self.assertEqual(context['AI']['context']['hash'],run['context']['hash'])
        artifact=self.hub.get(self.admin,'artifacts','REQ')
        self.hub.action(self.reviewer,'artifacts','REQ','revise',{'expected_revision':artifact['revision'],'content':{'rule':'Changed'}})
        with self.assertRaises(DomainError):self.role_action('claim')
        self.assertTrue(self.hub.get(self.admin,'role_runs','RUN')['stale'])

    def test_wrong_member_specialty_and_unknown_handoff_are_rejected(self):
        self.role();member=self.hub.get(self.admin,'members','AI')
        with self.hub.store.transaction() as db:
            member['specialty']='Developer-AI';self.hub.store.save(db,'members',member,member['revision'])
        with self.assertRaises(DomainError):self.role_action('claim')
        with self.hub.store.transaction() as db:
            member=self.hub.store.get(db,'members','AI');member['specialty']='BA-AI'
            self.hub.store.save(db,'members',member,member['revision'])
        claim=self.role_action('claim');lease=claim['lease_token']
        for step in claim['contract']['steps']:
            output={k:[] if k=='unknowns' else ['Fixture proposal'] for k in step['required_outputs']}
            values={'step_id':step['id'],'lease_token':lease,'commit':SHA,'context_hash':claim['context']['hash'],
                    'summary':'Fixture role output','evidence_refs':['fixture:role'],'output':output}
            if step['id']=='handoff':
                output['unknowns']=['Unresolved business rule']
                with self.assertRaises(DomainError):self.role_action('complete',**values)
            else:self.role_action('complete',**values)

    def test_qa_agent_cannot_forge_command_or_zero_test_pass(self):
        run=self.role('QA-AI');claim=self.role_action('claim');lease=claim['lease_token']
        for step in run['contract']['steps'][:4]:
            output={key:[] if key=='unknowns' else ['Fixture proposal'] for key in step['required_outputs']}
            self.role_action('complete',step_id=step['id'],lease_token=lease,commit=SHA,context_hash=run['context']['hash'],
                             summary='Fixture QA planning',output=output,evidence_refs=['fixture:QA'])
        with self.assertRaises(DomainError):self.role_action('begin-verification',step_id='verify')
        reservation=self.role_action('begin-verification',self.runner,step_id='verify')
        values={'step_id':'verify','verification_token':reservation['verification_token'],'commit':SHA,'context_hash':run['context']['hash'],
                'summary':'Fixture command','evidence_refs':['fixture:command'],'command':'fixture argv',
                'output_digest':'b'*64,'exit_code':0,'counts':{'executed':0,'failed':0,'skipped':0},'status':'Pass'}
        with self.assertRaises(DomainError):self.role_action('complete',self.runner,**values)
        values['counts']['executed']=1
        self.assertEqual(self.role_action('complete',self.runner,**values)['steps']['verify']['status'],'Pass')

    def test_atomic_budget_reservations_and_replays(self):
        self.hub.create(self.admin,'budgets',{'id':'B','project_id':'P','limit_tokens':100})
        def reserve(i):
            try:return self.hub.reserve_budget(self.agent,{'project_id':'P','call_id':'CALL'+str(i),'max_tokens':60})
            except DomainError:return None
        with ThreadPoolExecutor(max_workers=2) as executor:results=list(executor.map(reserve,[1,2]))
        self.assertEqual(sum(r is not None for r in results),1)
        accepted=next(r for r in results if r)
        self.hub.settle_budget(self.agent,{'project_id':'P','call_id':accepted['call_id'],'usage':{'total_tokens':1}})
        self.assertEqual(self.hub.get(self.admin,'budgets','B')['spent_tokens'],60)
        with self.assertRaises(DomainError):self.hub.reserve_budget(self.agent,{'project_id':'P','call_id':accepted['call_id'],'max_tokens':1})

    def test_search_is_scoped_exact_first_and_draft_excluded(self):
        self.hub.create(self.admin,'artifacts',{'id':'DRAFT','project_id':'P','type':'memory','title':'REQ domain value','content':{'proposal':'Unaccepted'}})
        result=self.hub.search(self.agent,'P','REQ')
        self.assertEqual([h['id'] for h in result['hits']],['REQ'])
        self.assertEqual(self.hub.retrieve(self.agent,{'project_id':'P','query':'Preserve value'})['documents'][0]['id'],'REQ')
        with self.assertRaises(DomainError):self.hub.search(self.agent,'other','REQ')

    def test_approved_semantic_aliases_are_scoped_and_cited(self):
        memory=self.hub.create(self.admin,'artifacts',{'id':'CONCEPTS','project_id':'P','type':'memory','title':'Terminology',
          'content':{'schema':'ai-sdlc-concepts/1','concepts':[{'aliases':['duplicate payment','thanh toán trùng']} ]}})
        result=self.hub.search(self.admin,'P','duplicate payment')
        self.assertEqual(result['expansion_sources'],[])
        self.hub.action(self.reviewer,'artifacts','CONCEPTS','approve',{'expected_revision':memory['revision'],'reason':'Reviewed terminology'})
        doc=self.hub.create(self.admin,'artifacts',{'id':'VI-RULE','project_id':'P','type':'requirement','title':'Thanh toán trùng','content':{'rule':'Chặn thanh toán trùng'}})
        self.hub.action(self.reviewer,'artifacts','VI-RULE','approve',{'expected_revision':doc['revision'],'reason':'Reviewed rule'})
        result=self.hub.search(self.admin,'P','duplicate payment')
        self.assertIn('VI-RULE',[hit['id'] for hit in result['hits']])
        self.assertEqual(result['expansion_sources'][0]['artifact_id'],'CONCEPTS')

    def test_maintenance_discovery_deduplicates_and_never_closes(self):
        self.hub.create(self.admin,'artifacts',{'id':'UNKNOWN','project_id':'P','type':'memory','title':'Unknown rule','content':{'question':'Behavior?'},'unknowns':['Need owner']})
        one=self.hub.discover_maintenance(self.runner,{'project_id':'P'})
        self.assertEqual(len(one['created_debt']),1)
        self.assertEqual(self.hub.discover_maintenance(self.runner,{'project_id':'P'})['created_debt'],[])
        self.assertEqual(self.hub.get(self.admin,'debt',one['created_debt'][0])['status'],'Detected')

    def test_incident_resolution_requires_accepted_task_and_independent_rca_closure(self):
        task=self.accepted_task()
        release_actor={'subject':'release','role':'release','project_id':'P'}
        release=self.hub.create(release_actor,'releases',{'id':'REL','project_id':'P','task_id':task['id'],'commit':SHA,
            'artifact_digest':'sha256:'+'b'*64,'config_refs':['fixture:config'],'recovery':'Fixture recovery','evidence_refs':['fixture:DEV']})
        with self.assertRaises(DomainError):self.hub.create(self.admin,'incidents',{'id':'BAD','project_id':'P','release_id':'REL','title':'Wrong environment','environment':'PROD','evidence_refs':['fixture:incident']})
        incident=self.hub.create(self.admin,'incidents',{'id':'INC','project_id':'P','release_id':'REL','title':'Incident fixture','environment':'DEV','trace_id':'c'*32,'evidence_refs':['fixture:incident']})
        telemetry={'id':'SPAN','project_id':'P','release_id':'REL','trace_id':'c'*32,'duration_ms':3,
                   'attributes':{'service.name':'fixture'},'source_ref':'fixture:OTel'}
        self.hub.create(self.integrator,'telemetry',telemetry)
        with self.assertRaises(DomainError):self.hub.create(self.integrator,'telemetry',{**telemetry,'id':'PRIVATE','attributes':{'customer.email':'not-allowed'}})
        self.assertEqual(len(self.hub.operations_trace(self.admin,'INC')['telemetry']),1)
        resolved=self.hub.action(self.reviewer,'incidents','INC','transition',{'expected_revision':incident['revision'],'status':'Resolved',
            'task_id':'T','root_cause':'Fixture verified cause','reason':'Fixture resolution','evidence_refs':['fixture:verification']})
        close={'expected_revision':resolved['revision'],'status':'Closed','reason':'Fixture RCA','learning':'Fixture learning',
               'preventive_actions':['task:T'],'evidence_refs':['fixture:RCA']}
        with self.assertRaises(DomainError):self.hub.action(self.reviewer,'incidents','INC','transition',close)
        other={'subject':'other-reviewer','role':'reviewer','project_id':'P'}
        self.assertEqual(self.hub.action(other,'incidents','INC','transition',close)['status'],'Closed')

    def test_public_ci_success_submission_is_denied_and_server_checks_app_commit(self):
        with self.assertRaises(DomainError):self.hub.create(self.integrator,'ci_evidence',{'id':'FAKE','project_id':'P'})
        self.hub.integration_policy={'P':{'repository':'example/project','required_checks':[{'name':'quality','app_id':12}],'enforce_acceptance':True}}
        check={'id':1,'name':'quality','app':{'id':12},'head_sha':SHA,'status':'completed','conclusion':'success','html_url':'https://github.com/example/project/checks/1'}
        with patch.dict(os.environ,{'AI_SDLC_GITHUB_TOKEN':'fixture-token'}),patch.object(GitHub,'pages',return_value=iter([check])):
            evidence=self.hub.ci_refresh(self.integrator,{'project_id':'P','commit':SHA})
        self.assertEqual(evidence['body']['checks'][0]['app_id'],12)
        with patch.dict(os.environ,{'AI_SDLC_GITHUB_TOKEN':'fixture-token'}),patch.object(GitHub,'pages',return_value=iter([{**check,'app':{'id':99}}])):
            with self.assertRaises(DomainError):self.hub.ci_refresh(self.integrator,{'project_id':'P','commit':SHA})
        with self.hub.store.connect() as db:self.hub.ci_required(db,{'project_id':'P','commit':SHA})
        self.hub.integration_policy['P']['required_checks'][0]['app_id']=13
        with self.hub.store.connect() as db:
            with self.assertRaises(DomainError):self.hub.ci_required(db,{'project_id':'P','commit':SHA})

    def test_pr_reservation_prevents_duplicate_writes_and_reconcile_uses_exact_marker(self):
        task=self.accepted_task();other={'subject':'other','role':'reviewer','project_id':'P'}
        auth=self.hub.create(other,'authorizations',{'id':'AUTH','project_id':'P','task_id':'T','head_branch':'fix/T','base_branch':'main','reason':'Fixture PR scope'})
        pr={'number':10,'head':{'sha':SHA},'html_url':'https://github.com/example/project/pull/10','body':'<!-- ai-sdlc-operation:AUTH-PR -->'}
        with patch.dict(os.environ,{'AI_SDLC_GITHUB_TOKEN':'fixture-token'}),patch.object(GitHub,'get',return_value={'object':{'sha':SHA}}),patch.object(GitHub,'post',side_effect=RuntimeError('Uncertain API outcome')) as post:
            with self.assertRaises(DomainError):self.hub.github_pr(self.integrator,{'project_id':'P','authorization_id':'AUTH'})
            self.assertEqual(post.call_count,1)
            with self.assertRaises(DomainError):self.hub.github_pr(self.integrator,{'project_id':'P','authorization_id':'AUTH'})
            self.assertEqual(post.call_count,1)
        with patch.dict(os.environ,{'AI_SDLC_GITHUB_TOKEN':'fixture-token'}),patch.object(GitHub,'get',return_value={'object':{'sha':SHA}}),patch.object(GitHub,'pages',return_value=iter([pr])):
            completed=self.hub.github_pr(self.integrator,{'project_id':'P','authorization_id':'AUTH'},reconcile=True)
        self.assertEqual(completed['status'],'Completed')
        self.assertEqual(self.hub.get(self.admin,'authorizations','AUTH')['status'],'Consumed')


class SecurityTests(unittest.TestCase):
    def test_introspection_validates_issuer_audience_time_and_explicit_grant(self):
        config={'endpoint':'https://idp.example.invalid/introspect','issuer':'https://idp.example.invalid',
                'audience':'hub','client_id':'hub','grants':{'idp-sub':{'subject':'member','role':'agent','project_id':'P'}}}
        identity=IntrospectionIdentity(config,'fixture-secret')
        claims={'active':True,'iss':config['issuer'],'aud':['hub'],'sub':'idp-sub','exp':time.time()+600}
        class Response:
            def __init__(self,value):self.value=value
            def read(self,size):return json.dumps(self.value).encode()
            def __enter__(self):return self
            def __exit__(self,*args):pass
        with patch('urllib.request.OpenerDirector.open',return_value=Response(claims)):
            self.assertEqual(identity.authenticate('fixture-token')['subject'],'member')
        for changes in [{'active':False},{'iss':'attacker'},{'aud':['other']},{'exp':time.time()-1},{'sub':'ungranted'}, {'nbf':'bad'},{'exp':float('nan')}]:
            with patch('urllib.request.OpenerDirector.open',return_value=Response({**claims,**changes})):
                with self.subTest(changes=changes),self.assertRaises(DomainError):identity.authenticate('fixture-token')

    def test_rate_limit_is_bounded_and_window_reopens(self):
        limiter=RateLimiter(limit=2,window=60,max_keys=1)
        limiter.check('one',0);limiter.check('one',1)
        with self.assertRaises(DomainError):limiter.check('one',2)
        with self.assertRaises(DomainError):limiter.check('two',3)
        limiter.check('two',61)

    def test_mounted_secrets_override_environment_and_symlinks_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            file=Path(tmp)/'secret';file.write_text('fixture-file-value')
            with patch.dict(os.environ,{'FIXTURE_SECRET':'env-value','FIXTURE_SECRET_FILE':str(file)}):
                self.assertEqual(secret('FIXTURE_SECRET'),'fixture-file-value')
            link=Path(tmp)/'link';link.symlink_to(file)
            with patch.dict(os.environ,{'FIXTURE_SECRET_FILE':str(link)}):
                with self.assertRaises(ValueError):secret('FIXTURE_SECRET')

    def test_signature_and_audit_detect_tampering_and_truncation(self):
        key='fixture-audit-key-32-characters-long';payload={'commit':SHA}
        envelope=sign(payload,key);self.assertTrue(verify(payload,envelope,key))
        with self.assertRaises(DomainError):verify({'commit':'b'*40},envelope,key)
        with tempfile.TemporaryDirectory() as tmp,patch.dict(os.environ,{'AI_SDLC_AUDIT_KEY':key}):
            store=Store(Path(tmp)/'db')
            with store.transaction() as db:store.event(db,'P','T','fixture','created',{})
            with store.connect() as db:chain=store.verify_chain(db,key)
            with store.transaction() as db:db.execute('UPDATE events SET action=?',('tampered',))
            with store.connect() as db:
                with self.assertRaises(DomainError):store.verify_chain(db,key,chain['head'])

    def test_encrypted_backup_roundtrip_refuses_wrong_key_and_nonempty_target(self):
        try:import cryptography
        except ImportError:self.skipTest('Optional cryptography adapter is not installed')
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);store=Store(root/'source');key=os.urandom(32)
            with store.transaction() as db:store.event(db,'P','T','fixture','created',{})
            backup=root/'backup.enc';export_backup(store,backup,key)
            self.assertNotIn(b'fixture',backup.read_bytes())
            target=Store(root/'target');self.assertTrue(restore_backup(target,backup,key)['restored'])
            with self.assertRaises(ValueError):restore_backup(target,backup,key)
            wrong=Store(root/'wrong')
            with self.assertRaises(Exception):restore_backup(wrong,backup,os.urandom(32))
            with wrong.connect() as db:self.assertEqual(db.execute('SELECT COUNT(*) AS n FROM events').fetchone()['n'],0)


if __name__=='__main__':unittest.main()
