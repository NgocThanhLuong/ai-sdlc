"""Paginated observations and explicitly authorized PR creation; no merge/deploy."""
import argparse
import json
import os
import re
import urllib.request
from urllib.parse import quote
from ..worker import Client


def repository_name(value):
    match=re.fullmatch(r'https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+?)(?:\.git)?/?',value)
    if not match:raise ValueError('Project repository must be a canonical GitHub URL')
    return match.group(1)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, msg, headers, newurl):
        raise ValueError('GitHub redirect refused; credentials remain on the configured host')


class GitHub:
    def __init__(self,token):
        if not token:raise ValueError('Configure GITHUB_TOKEN with repository read permissions')
        self.token=token

    def get(self,path):
        request=urllib.request.Request('https://api.github.com/'+path,headers={
            'Authorization':'Bearer '+self.token,'Accept':'application/vnd.github+json',
            'X-GitHub-Api-Version':'2022-11-28','User-Agent':'AI-SDLC-Hub'})
        with urllib.request.build_opener(NoRedirect()).open(request,timeout=30) as response:
            raw=response.read(8000001)
            if len(raw)>8000000:raise ValueError('GitHub response exceeded size budget')
            return json.loads(raw)

    def pages(self,path,key=None,max_pages=1000):
        separator='&' if '?' in path else '?'
        for page in range(1,max_pages+1):
            result=self.get(path+separator+'per_page=100&page='+str(page))
            records=result if key is None else result[key]
            if not isinstance(records,list):raise ValueError('Invalid paginated GitHub response')
            yield from records
            if len(records)<100:return
        raise ValueError('GitHub pagination cap reached; synchronization incomplete')

    def post(self,path,data):
        if not re.fullmatch(r'repos/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+/pulls',path):
            raise ValueError('Only an explicitly authorized PR creation is supported')
        request=urllib.request.Request('https://api.github.com/'+path,data=json.dumps(data).encode(),headers={
            'Authorization':'Bearer '+self.token,'Accept':'application/vnd.github+json',
            'X-GitHub-Api-Version':'2022-11-28','Content-Type':'application/json','User-Agent':'AI-SDLC-Hub'})
        with urllib.request.build_opener(NoRedirect()).open(request,timeout=30) as response:
            raw=response.read(2000001)
            if len(raw)>2000000:raise ValueError('PR response exceeded budget')
            return json.loads(raw)

    def snapshot(self,repository,commit=None):
        if not re.fullmatch(r'[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+',repository):raise ValueError('Invalid repository')
        records=[]
        issues=self.pages('repos/'+repository+'/issues?state=all')
        for issue in issues:
            records.append({'kind':'pr' if 'pull_request' in issue else 'issue','external_id':str(issue['number']),
                'title':issue['title'],'content':{'repository':repository,'number':issue['number'],
                    'url':issue['html_url'],'state':issue['state'],'body':issue.get('body') or '',
                    'updated_at':issue['updated_at'],'source':'GitHub REST API'}})
        if commit:
            if not re.fullmatch('[a-f0-9]{40}',commit):raise ValueError('Expected full commit SHA')
            runs=self.pages('repos/'+repository+'/commits/'+commit+'/check-runs',key='check_runs')
            for check in runs:
                records.append({'kind':'check','external_id':str(check['id']),'title':check['name'],
                    'content':{'repository':repository,'commit':check['head_sha'],'status':check['status'],
                        'conclusion':check['conclusion'],'url':check.get('html_url'),
                        'source':'GitHub Checks API'}})
        return records


def main():
    p=argparse.ArgumentParser(description='Import GitHub observations into a project')
    p.add_argument('--hub',default='http://127.0.0.1:8080');p.add_argument('--project',required=True)
    p.add_argument('--commit');p.add_argument('--consume-webhooks',action='store_true')
    args=p.parse_args();client=Client(args.hub,os.environ.get('AI_SDLC_INTEGRATOR_TOKEN',''))
    project=client.call('/api/projects/'+args.project);repo=repository_name(project['repository'])
    github=GitHub(os.environ.get('GITHUB_TOKEN',''))
    records=github.snapshot(repo,args.commit)
    for offset in range(0,len(records),200):
        result=client.call('/api/integrations/github/sync',{'project_id':args.project,'repository':repo,
            'records':records[offset:offset+200]})
        print(json.dumps(result,ensure_ascii=False))
    if args.consume_webhooks:
        events=client.call('/api/integrations/github/inbox?project='+args.project)
        for event in events:
            client.call('/api/integrations/github/consume',{'project_id':args.project,'delivery_id':event['id']})

if __name__=='__main__':main()
