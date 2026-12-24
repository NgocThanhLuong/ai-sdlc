"""Wire the Rust `aisdlc` binary into the AI tools: guard hooks and the MCP server.

`sdlc.py guard enable|disable|status`: command guard (PreToolUse), prompt guard (secrets pasted in a prompt) for
Claude Code, and `beforeShellExecution` / `beforeSubmitPrompt` for Grok Build. Git hooks are installed by
`aisdlc guard install-git-hooks` (`--git`).
`sdlc.py mcp enable|disable|status`: registers `aisdlc mcp` for Claude Code, Grok Build, Copilot (VS Code) and Codex.
Only our own entries are added or removed; every other setting stays as it was.
"""
import json
import re
import shutil
import subprocess
from pathlib import Path

NAME = 'ai-sdlc'
TOOLS = 'Bash|PowerShell|Read|Edit|Write|MultiEdit|NotebookEdit|Grep|Glob'
CODEX = '.codex/config.toml'
CODEX_BEGIN, CODEX_END = '# ai-sdlc:begin', '# ai-sdlc:end'
CODEX_BLOCK = re.compile(r'\n?%s\n.*?%s\n' % (re.escape(CODEX_BEGIN), re.escape(CODEX_END)), re.S)
CALL = re.compile(r'"?([^"]*?aisdlc(?:\.(?i:exe))?)"?\s+(?:guard|mcp)\b')
OURS = re.compile(r'(^|[\\/"\s])aisdlc(\.(?i:exe))?"?\s+(guard\s+(tool|prompt)\b|mcp\b)')


def command(binary, *words):
    text = '"%s"' % binary if re.search(r'\s', binary) else binary
    return ' '.join([text, *words])


def is_ours(text):
    return isinstance(text, str) and bool(OURS.search(text))


def _read(core, root, name):
    path = Path(root) / name
    if not path.is_file():
        return {}
    data = core.read_json(path)
    if not isinstance(data, dict):
        raise ValueError('%s không phải object JSON' % name)
    return data


def _write(core, root, name, data):
    path = Path(root) / name
    if path.is_file() and core.read_json(path) == data:
        return  # nothing to say: keep the file byte for byte
    if data:
        core.write_text(root, name, json.dumps(data, ensure_ascii=False, indent=2) + '\n')
    elif path.is_file():
        path.unlink()


# --- Claude Code: .claude/settings.json ---------------------------------------------------------

def claude_hooks(settings, binary, on):
    settings = json.loads(json.dumps(settings))
    hooks = settings.get('hooks', {})
    if not isinstance(hooks, dict) or any(not isinstance(v, list) for v in hooks.values()):
        raise ValueError('.claude/settings.json: hooks có dạng không mong đợi')
    for event in list(hooks):
        groups = []
        for group in hooks[event]:
            inner = group.get('hooks') if isinstance(group, dict) else None
            if isinstance(inner, list) and any(is_ours(h.get('command')) for h in inner if isinstance(h, dict)):
                group = dict(group, hooks=[h for h in inner if not (isinstance(h, dict) and is_ours(h.get('command')))])
                if not group['hooks']:
                    continue
            groups.append(group)
        hooks[event] = groups
        if not groups:
            del hooks[event]
    if on:
        hooks.setdefault('PreToolUse', []).append({'matcher': TOOLS, 'hooks': [
            {'type': 'command', 'command': command(binary, 'guard', 'tool'), 'timeout': 10}]})
        hooks.setdefault('UserPromptSubmit', []).append({'hooks': [
            {'type': 'command', 'command': command(binary, 'guard', 'prompt', '--format', 'claude'), 'timeout': 10}]})
    if hooks:
        settings['hooks'] = hooks
    else:
        settings.pop('hooks', None)
    return settings


# --- Grok Build: .cursor/hooks.json -------------------------------------------------------------

def grok_hooks(data, binary, on):
    """Hook format taken from docs.grok.com/build, read 2026-12-23; not yet run against a real Grok Build."""
    data = json.loads(json.dumps(data))
    hooks = data.get('hooks', {})
    if not isinstance(hooks, dict) or any(not isinstance(v, list) for v in hooks.values()):
        raise ValueError('.cursor/hooks.json: hooks có dạng không mong đợi')
    for event in list(hooks):
        hooks[event] = [h for h in hooks[event] if not (isinstance(h, dict) and is_ours(h.get('command')))]
        if not hooks[event]:
            del hooks[event]
    if on:
        hooks.setdefault('beforeShellExecution', []).append(
            {'command': command(binary, 'guard', 'tool'), 'failClosed': True})
        hooks.setdefault('beforeSubmitPrompt', []).append(
            {'command': command(binary, 'guard', 'prompt', '--format', 'grok')})
    if hooks:
        data['version'] = data.get('version', 1)
        data['hooks'] = hooks
    else:
        data.pop('hooks', None)
        if set(data) <= {'version'}:
            data = {}
    return data


# --- MCP registration ----------------------------------------------------------------------------

def mcp_json(data, key, entry, on):
    data = json.loads(json.dumps(data))
    servers = data.get(key, {})
    if not isinstance(servers, dict):
        raise ValueError('%s có dạng không mong đợi' % key)
    current = servers.get(NAME)
    if on:
        if current is not None and not is_ours(command(current.get('command', ''), *current.get('args', []))):
            raise ValueError('Đã có server tên "%s" không phải của ai-sdlc; đổi tên hoặc xóa nó trước' % NAME)
        servers[NAME] = entry
    elif current is not None and is_ours(command(current.get('command', ''), *current.get('args', []))):
        del servers[NAME]
    if servers:
        data[key] = servers
    else:
        data.pop(key, None)
    return data


def codex_block(text, binary, on):
    text = CODEX_BLOCK.sub('', text)
    if on:
        if re.search(r'(?m)^\[mcp_servers\.%s\]' % re.escape(NAME), text):
            raise ValueError('%s đã có [mcp_servers.%s] không do ai-sdlc ghi' % (CODEX, NAME))
        text = text.rstrip('\n') + ('\n\n' if text.strip() else '') + '%s\n[mcp_servers.%s]\ncommand = %s\nargs = ["mcp"]\n%s\n' % (
            CODEX_BEGIN, NAME, json.dumps(binary), CODEX_END)
    return text


def providers_of(core, root):
    return core.read_json(Path(root) / '.ai-sdlc/install.json').get('providers', ['claude']) if (
        Path(root) / '.ai-sdlc/install.json').is_file() else ['claude']


def apply(core, root, what, on, binary, providers):
    done = []
    if what == 'guard':
        if 'claude' in providers:
            before = _read(core, root, '.claude/settings.json')
            _write(core, root, '.claude/settings.json', claude_hooks(before, binary, on))
            done.append('.claude/settings.json')
        if 'grok' in providers:
            before = _read(core, root, '.cursor/hooks.json')
            _write(core, root, '.cursor/hooks.json', grok_hooks(before, binary, on))
            done.append('.cursor/hooks.json')
        return done
    entry = {'command': binary, 'args': ['mcp']}
    if 'claude' in providers:
        _write(core, root, '.mcp.json', mcp_json(_read(core, root, '.mcp.json'), 'mcpServers', dict(entry, type='stdio'), on))
        done.append('.mcp.json')
    if 'grok' in providers:
        _write(core, root, '.cursor/mcp.json', mcp_json(_read(core, root, '.cursor/mcp.json'), 'mcpServers', dict(entry, type='stdio'), on))
        done.append('.cursor/mcp.json')
    if 'copilot' in providers:
        _write(core, root, '.vscode/mcp.json', mcp_json(_read(core, root, '.vscode/mcp.json'), 'servers', dict(entry, type='stdio'), on))
        done.append('.vscode/mcp.json')
    if 'codex' in providers:
        path = Path(root) / CODEX
        text = path.read_text(encoding='utf-8') if path.is_file() else ''
        after = codex_block(text, binary, on)
        if after != text:
            if after.strip():
                core.write_text(root, CODEX, after)
            else:
                path.unlink()
        done.append(CODEX)
    return done


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for v in value.values():
            yield from strings(v)
        yield command(value.get('command', ''), *value.get('args', [])) if isinstance(value.get('command'), str) and isinstance(value.get('args'), list) else ''
    elif isinstance(value, list):
        for v in value:
            yield from strings(v)


def _texts(core, path):
    """Every string of a JSON file. A file we cannot read, such as .vscode/mcp.json with comments, holds none of ours."""
    try:
        return list(strings(core.read_json(path)))
    except ValueError:
        return []


FILES = {'guard': {'claude': '.claude/settings.json', 'grok': '.cursor/hooks.json'},
         'mcp': {'claude': '.mcp.json', 'grok': '.cursor/mcp.json', 'copilot': '.vscode/mcp.json', 'codex': CODEX}}


def binary_of(core, root, what, providers):
    """The program our entries already call, so a refresh keeps the --binary a person gave. None without entries."""
    for name in (FILES[what][p] for p in providers if p in FILES[what]):
        path = Path(root) / name
        if not path.is_file():
            continue
        if name == CODEX:
            block = core.installer().CODEX_MCP.search(path.read_text(encoding='utf-8'))
            if block:
                return json.loads(re.search(r'(?m)^command = (.+)$', block.group(0)).group(1))
            continue
        for text in _texts(core, path):
            call = CALL.match(text)
            if call:
                return call.group(1)
    return None


def status(core, root, what, providers):
    files = FILES[what]
    out = {}
    for provider in providers:
        name = files.get(provider)
        path = Path(root) / name if name else None
        if not (path and path.is_file()):
            out[provider] = False
        elif provider == 'codex' and what == 'mcp':
            out[provider] = CODEX_BEGIN in path.read_text(encoding='utf-8')
        else:
            out[provider] = any(is_ours(t) for t in _texts(core, path))
    return out


def install_git_hooks(binary, repo):
    return subprocess.call([binary, 'guard', 'install-git-hooks'], cwd=str(repo))


def main(core, args):
    what, action = args.command, args.action or 'status'
    root = Path(args.root).resolve()
    providers = [p.strip() for p in args.providers.split(',')] if args.providers else providers_of(core, root)
    providers = ['grok' if p == 'cursor' else p for p in providers]
    binary = args.binary or 'aisdlc'
    if action == 'status':
        for provider, on in status(core, root, what, providers).items():
            print('%s: %s' % (provider, 'đã nối' if on else 'chưa nối'))
        return 0
    if action == 'enable' and not (shutil.which(binary) or Path(binary).is_file()):
        print('Cảnh báo: không thấy "%s" trên PATH. Hook guard của Grok Build chặn mọi lệnh khi binary thiếu '
              '(failClosed). Build binary (rust/dev.sh) rồi đặt vào PATH, hoặc truyền --binary <đường dẫn>.' % binary)
    done = apply(core, root, what, action == 'enable', binary, providers)
    print('%s %s: %s' % (what, 'đã bật' if action == 'enable' else 'đã tắt', ', '.join(done) or 'không có tool nào phù hợp'))
    if what == 'guard' and action == 'enable' and getattr(args, 'git', False):
        repo = core.installer().linked_repo(root) or root
        code = install_git_hooks(binary, repo)
        print('git hook: ' + ('đã cài' if code == 0 else 'lỗi (mã %d)' % code))
        return code
    return 0


def add_parsers(sub):
    for what in ('guard', 'mcp'):
        parser = sub.add_parser(what, help='Wire `aisdlc %s` into the AI tools' % what)
        parser.add_argument('action', nargs='?', choices=('enable', 'disable', 'status'))
        parser.add_argument('--providers', help='claude, codex, copilot, grok (default: the installed ones)')
        parser.add_argument('--binary', help='Path of the aisdlc binary (default: aisdlc on PATH)')
        if what == 'guard':
            parser.add_argument('--git', action='store_true', help='Also install the git pre-commit and pre-push hooks')
