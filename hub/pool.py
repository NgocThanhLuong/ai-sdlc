"""Fair project scheduling and detached workspaces; run inside an isolated worker container."""
import argparse
from collections import deque
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import time
from .worker import Client, Worker, execute, git_head, clean_workspace
from .role_worker import RoleWorker


class Workspaces:
    def __init__(self, root):
        self.root=Path(root).absolute()
        if self.root.is_symlink():raise ValueError('Workspace root must not be a symlink')
        self.root.mkdir(parents=True,exist_ok=True)
        self.root=self.root.resolve()

    def prepare(self, repository, key, commit):
        if not re.fullmatch('[A-Za-z0-9_.-]{1,96}',key) or not re.fullmatch('[a-f0-9]{40}',commit):
            raise ValueError('Invalid workspace identity/commit')
        repository=Path(repository).resolve()
        path=self.root/key
        if path.is_symlink():raise ValueError('Workspace path must not be a symlink')
        if path.exists():
            if git_head(path)!=commit:raise RuntimeError('Existing workspace differs from checkpoint; manual recovery required')
            clean_workspace(path);return path
        result=execute(['git','-c','core.hooksPath=/dev/null','worktree','add','--detach',str(path),commit],repository,60)
        if result.returncode:raise RuntimeError('Unable to provision exact-commit detached workspace')
        clean_workspace(path)
        if git_head(path)!=commit:raise RuntimeError('Provisioned workspace commit mismatch')
        return path


class FairQueue:
    def __init__(self, projects):self.projects=deque(projects)
    def select(self, available, slots):
        chosen=[]
        for _ in range(len(self.projects)):
            project=self.projects[0];self.projects.rotate(-1)
            candidates=available.get(project,[])
            if candidates:chosen.append((project,min(candidates,key=lambda t:(t.get('created_at',0),t['id']))))
            if len(chosen)>=slots:break
        return chosen


def read_credential(path):
    file=Path(path)
    if file.is_symlink() or not file.is_file() or file.stat().st_size>8192:
        raise ValueError('Invalid worker credential file')
    value=file.read_text().strip()
    if len(value)<24:raise ValueError('Worker credential file is empty/invalid')
    return value


class Pool:
    def __init__(self, config):
        self.config=config;self.specs={p['id']:p for p in config['projects']}
        if not self.specs or len(self.specs)!=len(config['projects']):raise ValueError('Unique pool project IDs required')
        self.queue=FairQueue(list(self.specs));self.workspaces=Workspaces(config['workspace_root'])
        self.attempts={}
        self.slots=config.get('max_workers',2)
        if type(self.slots) is not int or not 1<=self.slots<=32:raise ValueError('Invalid worker pool size')

    def clients(self, spec):
        return (Client(self.config['hub'],read_credential(spec['agent_token_file'])),
                Client(self.config['hub'],read_credential(spec['runner_token_file'])))

    def run_once(self):
        available={}
        for project,spec in self.specs.items():
            agent,runner=self.clients(spec)
            runner.call('/api/maintenance/discover',{'project_id':project})
            runner.call('/api/maintenance/tick',{'project_id':project})
            actor=agent.call('/api/me')['subject']
            member=agent.call('/api/members/'+actor)
            kind='tasks' if member['specialty']=='Developer-AI' else 'role_runs'
            tasks=agent.call('/api/'+kind+'?project='+project)
            available[project]=[{**t,'record_kind':kind} for t in tasks if t['status'] in {'Ready','Running'}
                                and not t.get('inflight') and (t.get('lease_expires') or 0)<=time.time()
                                and t.get('claimant') in {None,actor} and self.attempts.get((t['id'],t['revision']),0)<2]
        selected=self.queue.select(available,self.slots)
        with ThreadPoolExecutor(max_workers=self.slots) as executor:
            return list(executor.map(self.run_candidate,selected))

    def run_candidate(self, candidate):
        project,task=candidate;spec=self.specs[project]
        marker=(task['id'],task['revision']);self.attempts[marker]=self.attempts.get(marker,0)+1
        try:
            agent,runner=self.clients(spec)
            workspace=self.workspaces.prepare(spec['repository_path'],task['id'],task['commit'])
            config=json.loads(Path(spec['worker_config']).read_text())
            worker_class=Worker if task['record_kind']=='tasks' else RoleWorker
            result=worker_class(agent,runner,workspace,config).run(task['id'])
            return {'id':task['id'],'project_id':project,'status':result['status']}
        except Exception:
            # Do not log provider credentials, child output or connection URLs.
            return {'id':task['id'],'project_id':project,'attempt_status':'Blocked','reason':'Pool execution failed; inspect Hub task status and scoped checkpoint.'}


def main():
    parser=argparse.ArgumentParser(description='Run isolated workspaces with fair project scheduling')
    parser.add_argument('--config',required=True);parser.add_argument('--once',action='store_true')
    args=parser.parse_args();pool=Pool(json.loads(Path(args.config).read_text()))
    try:
        while True:
            print(json.dumps(pool.run_once()),flush=True)
            if args.once:return
            time.sleep(max(5,pool.config.get('poll_seconds',15)))
    except KeyboardInterrupt:pass


if __name__=='__main__':main()
