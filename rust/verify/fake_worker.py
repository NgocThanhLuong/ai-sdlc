"""Stands in for an AI tool: reads the MCP config the launcher wrote and does the task through the hub's tools.

Usage (as an `agents.commands` entry): python fake_worker.py {mcp_config} {task}
"""
import json
import os
import re
import subprocess
import sys

config, task = json.load(open(sys.argv[1]))['mcpServers']['ai-sdlc'], sys.argv[2]
server = subprocess.Popen([config['command'], *config['args']], env=dict(os.environ, **config['env']),
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding='utf-8')
count = 0


def ask(method, params):
    global count
    count += 1
    server.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': count, 'method': method, 'params': params}) + '\n')
    server.stdin.flush()
    return json.loads(server.stdout.readline())


def tool(name, **arguments):
    answer = ask('tools/call', {'name': name, 'arguments': dict(arguments, task=task)})
    result = answer.get('result', {})
    text = ''.join(c.get('text', '') for c in result.get('content', [])) or json.dumps(answer.get('error'))
    print('%s%s: %s' % (name, ' refused' if result.get('isError') or 'error' in answer else '', text[:600]))
    return text


ask('initialize', {'protocolVersion': '2025-06-18', 'capabilities': {}, 'clientInfo': {'name': 'fake', 'version': '1'}})
with open('src/calc.py', 'a', encoding='utf-8') as f:
    f.write('\n\ndef mul(a, b):\n    return a * b\n')
commit = tool('task_commit', message='Add mul')
tool('task_test')
if re.fullmatch(r'[0-9a-f]{40}', commit):
    tool('task_report', result={'status': 'done', 'summary': 'added mul', 'commit': commit})
server.stdin.close()
server.wait()
