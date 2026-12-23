"""Human-only actions: detect agent environments and require an interactive terminal.

This is a local speed bump, not the authority. The authority is CI: approvals and locks are accepted
only through a PR reviewed by a configured approver or a commit signed by one (Q4, PORT-08)."""
import os
import sys

from .util import AiSdlcError

# Environment variables set by AI coding tools in the shells they spawn (best effort; tools change).
AGENT_ENV = {
    'CLAUDECODE': 'claude',
    'CLAUDE_CODE_ENTRYPOINT': 'claude',
    'CODEX_SANDBOX': 'codex',
    'CODEX_SANDBOX_NETWORK_DISABLED': 'codex',
    'CODEX_MANAGED_BY_NPM': 'codex',
    'CURSOR_AGENT': 'cursor',
    'CURSOR_TRACE_ID': 'cursor',
    'COPILOT_AGENT_ACTION': 'copilot',
    'COPILOT_AGENT_CALLBACK_URL': 'copilot',
    'GITHUB_COPILOT_AGENT': 'copilot',
    'KIRO_AGENT': 'kiro',
    'AI_SDLC_AGENT': 'declared',
}


def agent_environment(environ=None):
    environ = os.environ if environ is None else environ
    for var, tool in AGENT_ENV.items():
        if environ.get(var):
            return tool
    return None


def require_human(action, environ=None, stdin=None):
    """Refuse when running under an AI tool or without an interactive terminal."""
    tool = agent_environment(environ)
    if tool:
        raise AiSdlcError('%s is a human-only action; refused inside an AI tool session (%s). '
                          'Ask the configured person to run it in their own terminal.' % (action, tool))
    stdin = sys.stdin if stdin is None else stdin
    if not (hasattr(stdin, 'isatty') and stdin.isatty()):
        raise AiSdlcError('%s needs an interactive terminal (a person must confirm).' % action)


def confirm_typed(prompt, expected, reader=input):
    value = reader('%s\nType %s to confirm: ' % (prompt, expected)).strip()
    if value != expected:
        raise AiSdlcError('Not confirmed.')
