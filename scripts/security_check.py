#!/usr/bin/env python3
"""Repository security baseline: syntax, dynamic eval and private-key material.
This small check supplements dependency/SAST/secret scanners in project CI.
"""
import ast
from pathlib import Path
import sys

root=Path(__file__).resolve().parents[1]
issues=[]
for folder in ('hub','scripts'):
    for path in (root/folder).rglob('*.py'):
        tree=ast.parse(path.read_text(),filename=str(path))
        for node in ast.walk(tree):
            if isinstance(node,ast.Call) and isinstance(node.func,ast.Name) and node.func.id in {'eval','exec'}:
                issues.append(str(path.relative_to(root))+': dynamic '+node.func.id)
        if '-----BEGIN '+'PRIVATE KEY-----' in path.read_text():
            issues.append(str(path.relative_to(root))+': private key material')
for issue in issues:print(issue)
print('Security baseline: '+str(len(issues))+' findings; project CI must also run approved SAST/dependency/secret tools.')
sys.exit(1 if issues else 0)
