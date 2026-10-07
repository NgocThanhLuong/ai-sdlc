"""CI-only actual Docker isolation and fresh-commit execution fixture."""
import json
import os
from pathlib import Path
import tempfile
from test_extended_execution import repository
from hub.sandbox import run_command
from hub.worker import parse_counts


def main():
    image=os.environ['TEST_RUNNER_IMAGE']
    with tempfile.TemporaryDirectory() as tmp:
        workspace=Path(tmp)/'repo';commit=repository(workspace)
        config={'require_sandbox':True,'runner_image':image}
        spec={'argv':['python','-B','-m','unittest','discover','-s','tests','-v'],'counts_format':'unittest'}
        result=run_command(spec,workspace,config,120)
        assert result.returncode==0,result.stderr
        counts=parse_counts(result.stdout+'\n'+result.stderr,workspace,spec)
        assert counts['executed']==1 and counts['failed']==0,counts
        probe={'argv':['python','-c','import pathlib,socket,json; print(json.dumps({"secrets":pathlib.Path("/run/secrets").exists(),"docker_socket":pathlib.Path("/var/run/docker.sock").exists(),"network_route":pathlib.Path("/proc/net/route").read_text().count("\\n")>1}))']}
        isolation=run_command(probe,workspace,config,60)
        observed=json.loads(isolation.stdout)
        assert observed=={'secrets':False,'docker_socket':False,'network_route':False},observed
        print(json.dumps({'commit':commit,'tests':counts,'isolation':observed,'runner_image':image}))


if __name__=='__main__':main()
