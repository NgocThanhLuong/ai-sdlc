"""Agent/runner adapters with scoped files, commit binding and observed command results."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import signal
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET
from urllib.parse import urlsplit
from .security import secret


class Client:
    def __init__(self,url,token):
        parsed=urlsplit(url)
        if parsed.scheme!='https' and not (parsed.scheme=='http' and parsed.hostname in {'127.0.0.1','localhost'}):
            raise ValueError('Hub endpoint requires HTTPS or loopback HTTP')
        if parsed.username or parsed.password or parsed.query or parsed.fragment:
            raise ValueError('Invalid Hub endpoint')
        self.url=url.rstrip('/'); self.token=token

    def call(self,path,data=None):
        request=urllib.request.Request(self.url+path,
            data=None if data is None else json.dumps(data).encode(),
            headers={'Authorization':'Bearer '+self.token,'Content-Type':'application/json'})
        try:
            from .security import NoRedirect
            with urllib.request.build_opener(NoRedirect()).open(request,timeout=30) as response:
                return json.load(response)
        except urllib.error.HTTPError as exc:
            raise RuntimeError(json.load(exc).get('error','Hub request failed')) from None


SAFE_ENV_NAMES={'PATH','LANG','LC_ALL','PYTHONUTF8','JAVA_HOME','MAVEN_HOME','GRADLE_HOME','NODE_PATH','TMPDIR','SYSTEMROOT','WINDIR'}


def child_env(names=()):
    if any(name.startswith('AI_SDLC_') for name in names):
        raise ValueError('Hub credentials may not be forwarded to child processes')
    return {k:v for k,v in os.environ.items() if k in SAFE_ENV_NAMES or k in names}


def execute(argv,workspace,timeout=300,input_text=None,env_names=()):
    if not isinstance(argv,list) or not argv or any(not isinstance(a,str) for a in argv):
        raise ValueError('Trusted command must be an argv list')
    # Isolate secrets and bound output; process groups allow timeout cleanup on POSIX.
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        process=subprocess.Popen(argv,cwd=workspace,stdin=subprocess.PIPE,stdout=out,stderr=err,
                                 env=child_env(env_names),start_new_session=os.name=='posix')
        try:
            process.communicate(input=None if input_text is None else input_text.encode(),timeout=timeout)
        except subprocess.TimeoutExpired:
            if os.name=='posix':
                os.killpg(process.pid,signal.SIGKILL)
            else:
                process.kill()
            process.communicate()
            raise
        out.seek(0);err.seek(0)
        stdout=out.read(2000001);stderr=err.read(2000001)
        if len(stdout)>2000000 or len(stderr)>2000000:
            raise RuntimeError('Command output exceeded evidence size budget')
        return subprocess.CompletedProcess(argv,process.returncode,stdout.decode('utf-8','replace'),stderr.decode('utf-8','replace'))


def git_head(workspace):
    result=execute(['git','rev-parse','HEAD'],workspace,30)
    if result.returncode:
        raise RuntimeError('Workspace must be a Git checkout')
    return result.stdout.strip()


def clean_workspace(workspace):
    result=execute(['git','status','--porcelain'],workspace,30)
    if result.returncode or result.stdout.strip():
        raise RuntimeError('Verification requires a clean committed workspace')


def scoped_path(workspace,path,allowed):
    rel=Path(path)
    if rel.is_absolute() or '..' in rel.parts or any(p.startswith('.') for p in rel.parts):
        raise ValueError('Unsafe patch path')
    root=Path(workspace).resolve(); target=(root/rel).resolve()
    if not target.is_relative_to(root) or not any(
            target.is_relative_to((root/p).resolve()) for p in allowed):
        raise ValueError('Patch is outside allowed paths')
    # Reject symlink ancestors even if resolving to a permitted directory.
    current=root
    for part in rel.parts:
        current=current/part
        if current.is_symlink():
            raise ValueError('Patch may not traverse symlinks')
    return target


def apply_changes(workspace,changes,allowed):
    if not isinstance(changes,list) or len(changes)>100:
        raise ValueError('Invalid patch list')
    prepared=[]; seen=set()
    for change in changes:
        path=change.get('path'); content=change.get('content')
        if not isinstance(path,str) or not isinstance(content,str) or len(content)>1000000 or path in seen:
            raise ValueError('Invalid/duplicate patch entry')
        seen.add(path); prepared.append((scoped_path(workspace,path,allowed),content))
    # Validate every path before writing any file.
    for path,content in prepared:
        path.parent.mkdir(parents=True,exist_ok=True); path.write_text(content,encoding='utf-8')
    return [c['path'] for c in changes]


def parse_counts(output,workspace,spec):
    format=spec.get('counts_format')
    if format=='unittest':
        runs=re.findall(r'Ran (\d+) tests? in ',output)
        if not runs:
            raise ValueError('Runner cannot determine executed unit count')
        failed=sum(int(n) for n in re.findall(r'(?:failures|errors)=(\d+)',output))
        skipped=sum(int(n) for n in re.findall(r'skipped=(\d+)',output))
        return {'executed':sum(map(int,runs))-skipped,'failed':failed,'skipped':skipped}
    if format=='junit':
        pattern=spec.get('reports','')
        if not pattern or Path(pattern).is_absolute() or '..' in Path(pattern).parts:
            raise ValueError('Invalid JUnit report path')
        files=list(Path(workspace).glob(pattern))
        if not files:
            raise ValueError('JUnit reports missing')
        result={'executed':0,'failed':0,'skipped':0}
        for file in files:
            if not file.resolve().is_relative_to(Path(workspace).resolve()) or file.stat().st_size>10000000:
                raise ValueError('Invalid JUnit report file')
            root=ET.parse(file).getroot()
            suites=[root] if root.tag=='testsuite' else list(root.iter('testsuite'))
            # Count leaf suites to avoid double-counting nested aggregate reports.
            for suite in suites:
                if list(suite.iter('testsuite'))[1:]:
                    continue
                tests=int(suite.get('tests','0')); skip=int(suite.get('skipped','0'))
                result['executed']+=tests-skip; result['skipped']+=skip
                result['failed']+=int(suite.get('failures','0'))+int(suite.get('errors','0'))
        return result
    raise ValueError('Unit command requires counts_format unittest or junit')


class Worker:
    def __init__(self,agent,runner,workspace,config):
        self.agent=agent; self.runner=runner; self.workspace=Path(workspace).resolve(); self.config=config
        self.lease=None

    def runtime_policy(self):
        controls=self.agent.call('/api/catalog').get('runtime_controls',{})
        for key in ['require_sandbox','enforce_model_budget']:
            if controls.get(key) and not self.config.get(key):
                raise RuntimeError('Server requires worker control: '+key)
        if controls.get('require_sandbox'):
            argv=self.config['model_adapter_argv']
            if len(argv)<3 or argv[1]!='-I' or not Path(argv[2]).is_absolute() or Path(argv[2]).resolve().is_relative_to(self.workspace):
                raise RuntimeError('Production adapter requires isolated Python and an absolute trusted script outside the workspace')

    def submit(self,client,task,action,**values):
        return client.call('/api/tasks/'+task['id']+'/'+action,
            {'expected_revision':task['revision'],**values})

    def verify(self,task,step):
        if git_head(self.workspace)!=task['commit']:
            raise RuntimeError('Runner workspace commit differs from task commit')
        clean_workspace(self.workspace)
        reservation=self.submit(self.runner,task,'begin-verification',step_id=step['id'])
        verification_token=reservation['verification_token']
        task=self.agent.call('/api/tasks/'+task['id'])
        spec=self.config['commands'].get(step['id'])
        if spec is None:
            if step['id']!='integration' or not self.config.get('integration_na_reason'):
                raise RuntimeError('Required runner command is not configured: '+step['id'])
            return self.submit(self.runner,task,'complete',step_id=step['id'],verification_token=verification_token,status='N/A',
                commit=task['commit'],context_hash=task['context']['hash'],
                summary='Integration không áp dụng theo runner configuration.',
                reason=self.config['integration_na_reason'],evidence_refs=['runner-config:integration'])
        if step['id']=='unit' and spec.get('counts_format')=='junit':
            # Stale XML must never make a zero-test command pass.
            for report in self.workspace.glob(spec['reports']):
                if not report.resolve().is_relative_to(self.workspace) or report.is_symlink():
                    raise RuntimeError('Unsafe JUnit report path')
                report.unlink()
        try:
            from .sandbox import run_command
            result=run_command(spec,self.workspace,self.config,min(int(spec.get('timeout_seconds',300)),900))
            code=result.returncode; output=result.stdout+'\n'+result.stderr
        except subprocess.TimeoutExpired:
            code=124; output='Command timed out; verify process/container cleanup before retry.'
        clean_workspace(self.workspace)
        values={'step_id':step['id'],'verification_token':verification_token,'status':'Pass' if code==0 else 'Fail',
            'commit':task['commit'],'context_hash':task['context']['hash'],
            'summary':'Command completed with exit code '+str(code), 'exit_code':code,
            'command':json.dumps(spec['argv']), 'output_digest':hashlib.sha256(output.encode()).hexdigest()}
        if step['id']=='unit':
            try:
                values['counts']=parse_counts(output,self.workspace,spec)
            except ValueError:
                values['counts']={'executed':0,'failed':1,'skipped':0}
                values['status']='Fail'; values['exit_code']=code if code else 65
            if values['counts']['executed']<=0 or values['counts']['failed']:
                values['status']='Fail'; values['exit_code']=code if code else 65
            if values['counts']['skipped']:
                values['reason']=spec.get('skipped_reason','')
        # Persist raw output only in a private runner evidence directory outside source scope.
        evidence=Path(self.config.get('evidence_directory',str(self.workspace/'.hub/evidence'))).resolve()
        evidence.mkdir(parents=True,exist_ok=True)
        os.chmod(evidence,0o700)
        for key,value in os.environ.items():
            if len(value)>=8 and any(part in key for part in ('TOKEN','SECRET','PASSWORD','API_KEY')):
                output=output.replace(value,'[REDACTED]')
        values['output_digest']=hashlib.sha256(output.encode()).hexdigest()
        target=evidence/(task['id']+'-'+step['id']+'-'+values['output_digest']+'.log')
        target.write_text(output,encoding='utf-8'); os.chmod(target,0o600)
        values['evidence_refs']=['runner-log:'+target.name]
        return self.submit(self.runner,task,'complete',**values)

    def model_step(self,task,step):
        context=self.agent.call('/api/tasks/'+task['id']+'/context')
        payload={'protocol':'ai-sdlc-adapter/1','step':step,'task':task,'context':context['AI'],
            'workspace':str(self.workspace),'allowed_paths':self.config['allowed_paths'],
            'data_egress_approved':self.config.get('data_egress_approved',False),
            'instructions':'Return JSON summary, evidence_refs and changes. Only implement may include file changes. Preserve approved rules and minimal necessary scope. Do not claim test results or approvals.'}
        payload['max_completion_tokens']=self.config.get('max_completion_tokens',4096)
        budget_call=None
        if self.config.get('enforce_model_budget'):
            budget_call='CALL-'+secrets.token_hex(16)
            self.agent.call('/api/budgets/reserve',{'project_id':task['project_id'],'call_id':budget_call,
                'max_tokens':500000+payload['max_completion_tokens'],'entity_id':task['id'],'entity_kind':'tasks'})
        self.submit(self.agent,task,'heartbeat',lease_token=self.lease)
        result=execute(self.config['model_adapter_argv'],self.workspace,180,json.dumps(payload,ensure_ascii=False),self.config.get('adapter_env_names',[]))
        if result.returncode or len(result.stdout)>2000000:
            raise RuntimeError('Model adapter failed')
        response=json.loads(result.stdout)
        if budget_call:
            self.agent.call('/api/budgets/settle',{'project_id':task['project_id'],'call_id':budget_call,
                'usage':response.get('model_metadata',{}).get('usage',{})})
        if not isinstance(response,dict) or not isinstance(response.get('summary'),str) or not response['summary'].strip():
            raise RuntimeError('Invalid model adapter response')
        if response.get('blocked_reason'):
            return self.submit(self.agent,self.agent.call('/api/tasks/'+task['id']),'block',lease_token=self.lease,reason=response['blocked_reason'])
        task=self.agent.call('/api/tasks/'+task['id'])
        changes=response.get('changes',[])
        if changes:
            if step['id']!='implement':
                raise RuntimeError('File changes are only allowed during implementation')
            clean_workspace(self.workspace)
            if git_head(self.workspace)!=task['commit']:
                raise RuntimeError('Implementation workspace differs from task baseline')
            paths=apply_changes(self.workspace,changes,self.config['allowed_paths'])
            staged=execute(['git','add','--',*paths],self.workspace,30)
            if staged.returncode:
                raise RuntimeError('Unable to stage scoped changes')
            diff=execute(['git','diff','--cached','--quiet'],self.workspace,30)
            if diff.returncode==1:
                commit=execute(['git','commit','-m','feat: implement '+task['id']],self.workspace,60)
                if commit.returncode:
                    raise RuntimeError('Unable to commit scoped implementation')
            elif diff.returncode!=0:
                raise RuntimeError('Unable to inspect staged diff')
            task=self.submit(self.agent,task,'bind-commit',lease_token=self.lease,commit=git_head(self.workspace))
        return self.submit(self.agent,task,'complete',lease_token=self.lease,
            step_id=step['id'],status='Fail' if any(c.get('status') in {'Fail','NotRun'} for c in response.get('criteria_results',[])) else 'Pass',commit=task['commit'],context_hash=task['context']['hash'],
            summary=response['summary'],evidence_refs=response.get('evidence_refs',[]),
            criteria_results=response.get('criteria_results'),model_metadata=response.get('model_metadata'))

    def run(self,task_id):
        self.runtime_policy()
        task=self.agent.call('/api/tasks/'+task_id)
        claim=self.submit(self.agent,task,'claim'); self.lease=claim['lease_token']
        try:
            for _ in range(30):
                task=self.agent.call('/api/tasks/'+task_id)
                if task['status'] in {'Failed','Blocked','ReadyForHumanReview','Accepted','Stale'}:
                    return task
                step=next((s for s in task['process']['steps'] if s['id'] not in task['steps']
                    and all(task['steps'].get(d,{}).get('status') in {'Pass','N/A'} for d in s['depends_on'])),None)
                if not step:
                    return task
                if step['kind']=='review':
                    return self.submit(self.agent,task,'wait-review',lease_token=self.lease)
                task=self.submit(self.agent,task,'heartbeat',lease_token=self.lease)
                if step['kind']=='command':
                    task=self.verify(task,step)
                else:
                    task=self.model_step(task,step)
            raise RuntimeError('Workflow execution exceeded step budget')
        except Exception:
            # Checkpoint stays durable. Never invent output or replay unknown side effects.
            current=self.agent.call('/api/tasks/'+task_id)
            if current.get('status') not in {'Failed','Accepted','ReadyForHumanReview','Stale'}:
                try:
                    self.submit(self.agent,current,'block',lease_token=self.lease,
                                reason='Worker bị gián đoạn. Kiểm tra workspace và evidence trước khi resume.')
                except RuntimeError:
                    pass
            raise


def main():
    p=argparse.ArgumentParser(description='AI SDLC agent/runner adapter')
    p.add_argument('--hub',default='http://127.0.0.1:8080')
    mode=p.add_mutually_exclusive_group(required=True)
    mode.add_argument('--task')
    mode.add_argument('--project')
    p.add_argument('--poll-interval',type=int,default=15)
    p.add_argument('--workspace',required=True)
    p.add_argument('--config',required=True)
    args=p.parse_args()
    agent=secret('AI_SDLC_AGENT_TOKEN'); runner=secret('AI_SDLC_RUNNER_TOKEN')
    if not agent or not runner:
        p.error('Cần AI_SDLC_AGENT_TOKEN và AI_SDLC_RUNNER_TOKEN.')
    config=json.loads(Path(args.config).read_text())
    worker=Worker(Client(args.hub,agent),Client(args.hub,runner),args.workspace,config)
    if args.task:
        result=worker.run(args.task)
        print(json.dumps({'task_id':result['id'],'status':result['status'],'revision':result['revision']},ensure_ascii=False))
        return
    attempts={}
    try:
        while True:
            worker.runner.call('/api/maintenance/tick',{'project_id':args.project})
            tasks=worker.agent.call('/api/tasks?project='+args.project)
            member=worker.agent.call('/api/me')['subject']
            for task in tasks:
                marker=(task['id'],task['revision'])
                if task['status'] not in {'Ready','Running'} or task.get('inflight') or (task.get('lease_expires') or 0)>time.time() or attempts.get(marker,0)>=2:
                    continue
                if task.get('claimant') not in {None,member}:
                    continue
                attempts[marker]=attempts.get(marker,0)+1
                try:
                    result=worker.run(task['id'])
                    print(json.dumps({'task_id':result['id'],'status':result['status']},ensure_ascii=False),flush=True)
                except Exception as exc:
                    print(json.dumps({'task_id':task['id'],'status':'Blocked','error':str(exc)},ensure_ascii=False),flush=True)
            time.sleep(max(5,args.poll_interval))
    except KeyboardInterrupt:
        pass


if __name__=='__main__':
    main()
