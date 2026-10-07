"""Fresh exact-commit sandbox; no host fallback when production isolation is required."""
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import tempfile
from .worker import execute, git_head, clean_workspace


def isolated_argv(image,workspace,name,argv,uid=None):
    if not isinstance(image,str) or not re.fullmatch(r'[A-Za-z0-9._:/-]+@sha256:[a-f0-9]{64}',image):
        raise ValueError('Runner image must use a reviewed immutable sha256 digest')
    root=Path(workspace)
    if root.is_symlink() or not root.is_dir():raise ValueError('Invalid sandbox workspace')
    if not isinstance(argv,list) or not argv or any(not isinstance(v,str) or '\x00' in v for v in argv):
        raise ValueError('Invalid sandbox command argv')
    uid=os.getuid() if uid is None else uid
    if uid==0:raise ValueError('Production runner controller must run as non-root')
    return ['docker','run','--rm','--name',name,'--network','none','--read-only',
            '--user',str(uid)+':'+str(os.getgid()),'--cap-drop','ALL','--security-opt','no-new-privileges:true',
            '--pids-limit','128','--memory','512m','--cpus','1',
            '--tmpfs','/tmp:rw,nosuid,nodev,size=128m',
            '--mount','type=bind,src='+str(root.resolve())+',dst=/workspace',
            '--workdir','/workspace','--env','PYTHONDONTWRITEBYTECODE=1',image,*argv]


def copy_reports(spec,source,target):
    if spec.get('counts_format')!='junit':return
    pattern=spec.get('reports','')
    if not pattern or Path(pattern).is_absolute() or '..' in Path(pattern).parts:
        raise ValueError('Invalid isolated report pattern')
    files=list(source.glob(pattern))
    if len(files)>1000:raise ValueError('Too many isolated reports')
    for file in files:
        if file.is_symlink() or not file.is_file() or not file.resolve().is_relative_to(source) or file.stat().st_size>10000000:
            raise ValueError('Unsafe isolated report')
        destination=target/file.relative_to(source)
        if destination.is_symlink() or not destination.resolve().is_relative_to(target):raise ValueError('Unsafe report destination')
        destination.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(file,destination)


def run_command(spec,workspace,config,timeout=300,input_text=None):
    if not config.get('require_sandbox'):
        return execute(spec['argv'],workspace,timeout,input_text)
    name='ai-sdlc-run-'+secrets.token_hex(12)
    # Validate before provisioning; unavailable/invalid isolation never executes the command on host.
    isolated_argv(config.get('runner_image'),workspace,name,spec['argv'])
    workspace=Path(workspace).resolve();commit=git_head(workspace);clean_workspace(workspace)
    with tempfile.TemporaryDirectory(prefix='ai-sdlc-verify-') as tmp:
        snapshot=Path(tmp)/'source'
        added=execute(['git','-c','core.hooksPath=/dev/null','worktree','add','--detach',str(snapshot),commit],workspace,60)
        if added.returncode:raise RuntimeError('Unable to provision fresh verification snapshot')
        try:
            argv=isolated_argv(config.get('runner_image'),snapshot,name,spec['argv'])
            try:result=execute(argv,snapshot,timeout,input_text)
            except subprocess.TimeoutExpired:
                try:execute(['docker','rm','--force',name],workspace,30)
                except Exception:raise RuntimeError('Runner timeout; container cleanup failed and requires operator recovery') from None
                raise
            clean_workspace(snapshot)
            copy_reports(spec,snapshot,workspace)
            return result
        finally:
            removed=execute(['git','worktree','remove','--force',str(snapshot)],workspace,30)
            if removed.returncode:raise RuntimeError('Verification snapshot cleanup failed; operator recovery required')
