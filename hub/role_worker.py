"""BA-AI/SA-AI/QA-AI execution adapter; artifacts stay Draft, acceptance stays human."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
from .worker import Worker, Client, execute, clean_workspace, git_head, apply_changes, parse_counts
from .security import secret


class RoleWorker(Worker):
    def submit(self, client, run, action, **values):
        return client.call('/api/role_runs/'+run['id']+'/'+action,{'expected_revision':run['revision'],**values})

    def model_step(self, run, step):
        clean_workspace(self.workspace)
        if git_head(self.workspace)!=run['commit']: raise RuntimeError('Role workspace differs from run commit')
        payload={'protocol':'ai-sdlc-role-adapter/1','run':run,'step':step,'context':run['context'],
                 'workspace':str(self.workspace),'allowed_paths':self.config['allowed_paths'],
                 'data_egress_approved':self.config.get('data_egress_approved',False),
                 'max_completion_tokens':self.config.get('max_completion_tokens',4096)}
        call_id=None
        if self.config.get('enforce_model_budget'):
            call_id='CALL-'+secrets.token_hex(16)
            self.agent.call('/api/budgets/reserve',{'project_id':run['project_id'],'call_id':call_id,
                            'max_tokens':500000+payload['max_completion_tokens'],'entity_id':run['id'],'entity_kind':'role_runs'})
        result=execute(self.config['model_adapter_argv'],self.workspace,180,json.dumps(payload),
                       self.config.get('adapter_env_names',[]))
        if result.returncode: raise RuntimeError('Role model adapter failed')
        response=json.loads(result.stdout)
        if not isinstance(response,dict): raise RuntimeError('Invalid role adapter output')
        if call_id:
            self.agent.call('/api/budgets/settle',{'project_id':run['project_id'],'call_id':call_id,
                            'usage':response.get('model_metadata',{}).get('usage',{})})
        if response.get('blocked_reason'):
            return self.submit(self.agent,run,'block',lease_token=self.lease,reason=response['blocked_reason'])
        changes=response.get('changes',[])
        if changes:
            if run['role']!='QA-AI' or step['id']!='automate': raise RuntimeError('Only QA automate may change test files')
            paths=apply_changes(self.workspace,changes,self.config.get('qa_allowed_paths',['tests','src/test']))
            for argv in [['git','add','--',*paths],['git','commit','-m','test: automate '+run['id']]]:
                if execute(argv,self.workspace,60).returncode: raise RuntimeError('Unable to commit QA test changes')
            run=self.submit(self.agent,run,'bind-commit',lease_token=self.lease,commit=git_head(self.workspace))
        clean_workspace(self.workspace)
        return self.submit(self.agent,run,'complete',lease_token=self.lease,step_id=step['id'],
                           commit=run['commit'],context_hash=run['context']['hash'],
                           summary=response.get('summary'),evidence_refs=response.get('evidence_refs'),output=response.get('output'))

    def verify(self, run, step):
        clean_workspace(self.workspace)
        if git_head(self.workspace)!=run['commit']: raise RuntimeError('QA runner workspace differs from run commit')
        spec=self.config.get('commands',{}).get('verify')
        if not spec: raise RuntimeError('Configure reviewed QA verification argv and test count format')
        if spec.get('counts_format')=='junit':
            pattern=spec.get('reports','')
            if not pattern or Path(pattern).is_absolute() or '..' in Path(pattern).parts:
                raise RuntimeError('Invalid QA JUnit report pattern')
            for file in self.workspace.glob(pattern):
                if file.is_symlink() or not file.resolve().is_relative_to(self.workspace):
                    raise RuntimeError('Unsafe QA JUnit report')
                file.unlink()
        reservation=self.submit(self.runner,run,'begin-verification',step_id=step['id'])
        run=self.agent.call('/api/role_runs/'+run['id'])
        try:
            from .sandbox import run_command
            result=run_command(spec,self.workspace,self.config,min(int(spec.get('timeout_seconds',300)),900))
            code=result.returncode; output=result.stdout+'\n'+result.stderr
        except subprocess.TimeoutExpired:
            code=124; output='QA verification timed out; process group killed.'
        clean_workspace(self.workspace)
        try: counts=parse_counts(output,self.workspace,spec)
        except ValueError: counts={'executed':0,'failed':1,'skipped':0}
        passed=code==0 and counts['executed']>0 and counts['failed']==0
        for name,value in os.environ.items():
            if len(value)>=8 and any(part in name for part in ('TOKEN','SECRET','PASSWORD','API_KEY')):
                output=output.replace(value,'[REDACTED]')
        hashed=hashlib.sha256(output.encode()).hexdigest()
        directory=Path(self.config.get('evidence_directory',str(self.workspace/'.hub/evidence'))).resolve()
        directory.mkdir(parents=True,exist_ok=True); os.chmod(directory,0o700)
        file=directory/(run['id']+'-verify-'+hashed+'.log'); file.write_text(output); os.chmod(file,0o600)
        return self.submit(self.runner,run,'complete',step_id=step['id'],status='Pass' if passed else 'Fail',
                           verification_token=reservation['verification_token'],commit=run['commit'],
                           context_hash=run['context']['hash'],summary='Observed QA command result',
                           evidence_refs=['runner-log:'+file.name],exit_code=code,counts=counts,
                           command=json.dumps(spec['argv']),output_digest=hashed,reason=spec.get('skipped_reason',''))

    def run(self, run_id):
        self.runtime_policy()
        run=self.agent.call('/api/role_runs/'+run_id)
        claim=self.submit(self.agent,run,'claim'); self.lease=claim['lease_token']
        try:
            for _ in range(20):
                run=self.agent.call('/api/role_runs/'+run_id)
                if run['status'] in {'Blocked','Failed','ReadyForHumanReview','Accepted'}: return run
                step=next((s for s in run['contract']['steps'] if s['id'] not in run['steps']),None)
                if not step:return run
                run=self.submit(self.agent,run,'heartbeat',lease_token=self.lease)
                run=self.verify(run,step) if step['kind']=='command' else self.model_step(run,step)
            raise RuntimeError('Role run step budget exceeded')
        except Exception:
            current=self.agent.call('/api/role_runs/'+run_id)
            if current['status'] not in {'Failed','Accepted','ReadyForHumanReview'}:
                try:self.submit(self.agent,current,'block',lease_token=self.lease,reason='Role worker interrupted; review workspace/evidence before resume.')
                except RuntimeError:pass
            raise


def main():
    parser=argparse.ArgumentParser(description='Execute a versioned BA-AI/SA-AI/QA-AI role run')
    parser.add_argument('--hub',default='http://127.0.0.1:8080');parser.add_argument('--run',required=True)
    parser.add_argument('--workspace',required=True);parser.add_argument('--config',required=True)
    args=parser.parse_args()
    agent,runner=secret('AI_SDLC_AGENT_TOKEN'),secret('AI_SDLC_RUNNER_TOKEN')
    if not agent or not runner:parser.error('Configure independent agent/runner identities')
    worker=RoleWorker(Client(args.hub,agent),Client(args.hub,runner),args.workspace,json.loads(Path(args.config).read_text()))
    result=worker.run(args.run)
    print(json.dumps({'id':result['id'],'role':result['role'],'status':result['status']}))


if __name__=='__main__':main()
