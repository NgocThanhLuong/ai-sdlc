"""Executable business cases and static architecture probes; no eval or shell templates."""
import argparse
import ast
import json
from pathlib import Path
import re
import subprocess
from .store import digest
from .worker import execute, git_head, clean_workspace


def validate_contract(contract):
    if not isinstance(contract,dict) or contract.get('schema')!='ai-sdlc-domain/1':
        raise ValueError('Expected ai-sdlc-domain/1 contract')
    cases=contract.get('cases')
    if not isinstance(cases,list) or not 1<=len(cases)<=1000:
        raise ValueError('Domain contract requires executable cases')
    ids=set()
    for case in cases:
        if not isinstance(case,dict) or not re.fullmatch('[A-Za-z0-9_.-]{1,96}',str(case.get('id',''))) or case['id'] in ids:
            raise ValueError('Unique domain case IDs required')
        ids.add(case['id'])
        if not isinstance(case.get('input'),dict) or not isinstance(case.get('expected'),dict) or not case['expected']:
            raise ValueError('Case needs structured input and explicit expected fields')
        if not isinstance(case.get('ac_refs'),list) or not case['ac_refs'] or any(not isinstance(r,str) or not r for r in case['ac_refs']):
            raise ValueError('Domain case must map to acceptance criteria')
    return contract


def lookup(value,path):
    for key in path.split('.'):
        if not isinstance(value,dict) or key not in value:raise ValueError('Observed output missing '+path)
        value=value[key]
    return value


def run_domain(contract,argv,workspace,commit):
    validate_contract(contract)
    if git_head(workspace)!=commit:raise ValueError('Contract runner commit mismatch')
    clean_workspace(workspace)
    results=[]
    for case in contract['cases']:
        try:
            result=execute(argv,workspace,60,json.dumps({'case_id':case['id'],'input':case['input']}))
            observed=json.loads(result.stdout) if result.returncode==0 else None
            passed=result.returncode==0 and all(digest(lookup(observed,path))==digest(expected) for path,expected in case['expected'].items())
            detail='Observed output matches explicit expected fields' if passed else 'Observed behavior differs from contract'
        except (ValueError,RuntimeError,subprocess.TimeoutExpired):
            passed=False;detail='Contract adapter failed or produced invalid output'
        results.append({'id':case['id'],'ac_refs':case['ac_refs'],'status':'Pass' if passed else 'Fail','summary':detail})
    clean_workspace(workspace)
    return {'commit':commit,'contract_hash':digest(contract),'executed':len(results),
            'failed':sum(r['status']=='Fail' for r in results),'cases':results}


def imports(path,content):
    if path.suffix=='.py':
        tree=ast.parse(content)
        return [node.module or '' if isinstance(node,ast.ImportFrom) else alias.name
                for node in ast.walk(tree) if isinstance(node,(ast.Import,ast.ImportFrom))
                for alias in (node.names if isinstance(node,ast.Import) else [None])]
    if path.suffix=='.java':return re.findall(r'^\s*import\s+(?:static\s+)?([\w.*]+)\s*;',content,re.M)
    if path.suffix=='.cs':return re.findall(r'^\s*(?:global\s+)?using\s+([\w.]+)\s*;',content,re.M)
    if path.suffix in {'.ts','.tsx','.js','.jsx'}:return re.findall(r'''(?:from\s+|require\(\s*)['"]([^'"]+)['"]''',content)
    if path.suffix=='.go':return re.findall(r'^\s*(?:import\s+)?"([\w./-]+)"',content,re.M)
    if path.suffix=='.rs':return re.findall(r'^\s*use\s+([\w:]+)',content,re.M)
    return None


def architecture_probe(root,rules):
    root=Path(root).resolve();violations=[];inspected=0;unsupported=[]
    if not isinstance(rules,list) or not rules:raise ValueError('Architecture rules required')
    for rule in rules:
        folder=Path(rule['source'])
        if folder.is_absolute() or '..' in folder.parts or not isinstance(rule.get('forbidden_import_prefixes'),list):
            raise ValueError('Unsafe architecture rule')
        candidate=root/folder
        if any(part.is_symlink() for part in [candidate,*candidate.parents] if part.is_relative_to(root)):
            raise ValueError('Symlink architecture source is forbidden')
        source=candidate.resolve()
        if not source.is_relative_to(root) or source.is_symlink() or not source.is_dir():raise ValueError('Invalid architecture source')
        for path in source.rglob('*'):
            if path.is_dir():continue
            if path.is_symlink() or not path.resolve().is_relative_to(root):raise ValueError('Symlink escapes architecture scope')
            if path.stat().st_size>1000000:raise ValueError('Architecture source exceeds budget')
            if path.suffix not in {'.py','.java','.ts','.tsx','.js','.jsx','.cs','.go','.rs'}:
                unsupported.append(str(path.relative_to(root)));continue
            refs=imports(path,path.read_text())
            inspected+=1
            for reference in refs:
                if any(reference.startswith(prefix) for prefix in rule['forbidden_import_prefixes']):
                    violations.append({'rule_id':rule['id'],'path':str(path.relative_to(root)),'import':reference})
    if inspected==0:raise ValueError('Architecture probe inspected zero supported source files')
    return {'inspected_files':inspected,'violations':violations,'unsupported_files':unsupported,
            'scope':'static import declarations only; dynamic/reflection/generated dependencies require separate review'}


def main():
    parser=argparse.ArgumentParser(description='Run explicit domain/architecture probes')
    parser.add_argument('--spec',required=True);parser.add_argument('--workspace',required=True)
    parser.add_argument('--config');parser.add_argument('--commit',required=True)
    args=parser.parse_args();spec=json.loads(Path(args.spec).read_text())
    if spec.get('source',{}).get('status')!='Approved' or not spec.get('source',{}).get('hash'):
        parser.error('Export an approved, source-hashed contract before probing')
    if spec['source']['hash']!=digest({'content':spec['content'],'unknowns':[]}):
        parser.error('Contract projection source hash mismatch')
    if git_head(args.workspace)!=args.commit:parser.error('Workspace commit differs from specified commit')
    if spec['content'].get('schema')=='ai-sdlc-domain/1':
        if not args.config:parser.error('Configure reviewed domain adapter argv')
        config=json.loads(Path(args.config).read_text())
        report=run_domain(spec['content'],config['adapter_argv'],args.workspace,args.commit)
        failed=report['failed']
    else:
        clean_workspace(args.workspace)
        report=architecture_probe(args.workspace,spec['content']['rules']);failed=len(report['violations'])
        report['commit']=args.commit;report['source']=spec['source']
    print(json.dumps(report,ensure_ascii=False,indent=2))
    raise SystemExit(1 if failed else 0)


if __name__=='__main__':main()
