"""Instance layout and `project.json` schema 2.0."""
import copy
from pathlib import Path

from . import SCHEMA_VERSION, __version__
from .util import AiSdlcError, read_json, write_json

TOOLS = ('claude', 'cursor', 'codex', 'copilot', 'kiro')
GATES = ('specify', 'clarify', 'checklist', 'plan', 'test')
APPROVER_KEYS = GATES + ('plan_uiux', 'release')
STATUSES = ('unconfigured', 'configured', 'upgrading')
INSTANCE_DIRS = ('specs', 'approvals', 'locks', 'evidence', 'runs', 'feedback', 'memory',
                 'reports', 'survey', 'hooks')


class Instance:
    """Paths of an ai-sdlc instance inside a project."""

    def __init__(self, root):
        self.root = Path(root).resolve()
        self.dir = self.root / '.ai-sdlc'
        self.project_file = self.dir / 'project.json'
        self.manifest_file = self.dir / 'manifest.json'
        self.journal_file = self.dir / '.init-journal.json'
        self.secrets_file = self.dir / 'secrets.json'
        self.debt_file = self.dir / 'debt.json'

    def path(self, *parts):
        return self.dir.joinpath(*parts)

    def rel(self, path):
        return Path(path).resolve().relative_to(self.root).as_posix()

    def exists(self):
        return self.project_file.is_file()

    def load(self):
        return read_json(self.project_file)


def default_project(detection=None):
    det = detection or {}
    return {
        'schema_version': SCHEMA_VERSION,
        'ai_sdlc_version': __version__,
        'status': 'unconfigured',
        'profiles': det.get('profiles', []),
        'components': det.get('components', []),
        'commands': {'build': None, 'unit': None, 'integration': None, 'security': None,
                     'format': None, **det.get('commands', {})},
        'paths': {'source': [], 'tests': [], 'test_patterns': [], 'protected': ['.env*'],
                  'generated': ['.ai-sdlc/generated/'], **det.get('paths', {})},
        'approvers': {key: [] for key in APPROVER_KEYS},
        'approval': {'methods': ['pr_review', 'signed_commit'], 'signers': {}},
        'permissions': {'push': False, 'create_pr': False, 'merge': False, 'deploy_prod': False},
        'policy': {'max_retry': 2, 'required_human_approval': True, 'auto_close_debt': False,
                   'locked_tests_local': 'warn', 'locked_tests_ci': 'fail', 'unscoped_source_changes': 'fail'},
        'tools': det.get('tools') or list(TOOLS),
        'ci': {'provider': det.get('ci_provider', 'github'), 'rerun': []},
        'agents': {
            'isolation': {'reviewer-AI': 'L2', 'test-writer-AI': 'L2', 'default': 'L3'},
            'budgets': {'default': {'max_turns': 40, 'max_minutes': 20}},
            'parallel': {'enabled': False, 'max_workers': 4},
            'models': {},
            'cross_tool_review': True,
            'advanced': {'test_gaming_audit': True, 'role_context_packs': True,
                         'prompt_injection_guard': True, 'multi_lens_review': False,
                         'mutation_testing': False},
        },
        'skill_rules': {
            'docs': ['doc-writing-AI'],
            'design.backend': ['backend-design-AI'],
            'design.frontend': ['frontend-design-AI'],
            'design.uiux': ['uiux-design-AI'],
            'design.architecture': ['architecture-design-AI'],
            'check.coverage': ['coverage-check-AI'],
            'check.secrets': ['secret-scan-AI'],
        },
        'external_skills': [],
        'docs': {'language': 'vi', 'keep_english_terms': True, 'glossary': None},
        'coverage': {'report': None, 'format': None, 'diff_min': 80, 'max_drop': 0.5,
                     'baseline': None, **det.get('coverage', {})},
        'secret_scan': {'scanner': 'betterleaks', 'network_verification': False,
                        'history_scan': 'weekly', 'allowlist': '.ai-sdlc/secret-allowlist.json',
                        'pii': 'warn', **det.get('secret_scan', {})},
        'scale': {'large_repo': {'files': 2000, 'components': 3}, 'commit_map': False,
                  'map_budget_tokens': 1500, 'hotspot_days': 90,
                  'code_graph': {'tool': 'codebase-memory-mcp', 'enabled': False, 'rebuild_on': 'commit'}},
        'memory': {'dir': '.ai-sdlc/memory', 'review_days': 90, 'import_from_tools': False,
                   'external': 'projectmem', 'external_enabled': False},
        'cowork': {'claim_ttl': {'agent': '1h', 'human': '1d'}, 'draft_pr_as_claim': True,
                   'handoff_on_session_end': True,
                   'external_tools': {'backlog-md': False, 'coord': False}},
        'optimize': {'instruction_budget_tokens': 2000, 'summarize_command_output': True,
                     'external_tools': {'ast-grep': False, 'ccusage': False, 'repomix': False,
                                        'rtk-oss': False, 'serena': False}},
        'telemetry': {'enabled': False, 'otlp_endpoint': 'http://localhost:4318', 'backend': 'langfuse',
                      'capture_prompt_content': True, 'retention_days': 30, 'viewers': 'team'},
    }


def fill_defaults(cfg):
    """Add any missing keys from the defaults without touching existing values."""
    base = default_project()

    def merge(dst, src):
        for key, value in src.items():
            if key not in dst:
                dst[key] = copy.deepcopy(value)
            elif isinstance(value, dict) and isinstance(dst[key], dict) and key not in ('commands', 'approvers'):
                merge(dst[key], value)
        return dst

    return merge(cfg, base)


def validate_project(cfg, known_profiles=()):
    """Return (errors, warnings)."""
    errors, warnings = [], []
    if not isinstance(cfg, dict):
        return ['project.json must be an object'], []
    if cfg.get('schema_version') != SCHEMA_VERSION:
        errors.append('Unsupported project schema_version %r (expected %s); run `ai-sdlc upgrade`'
                      % (cfg.get('schema_version'), SCHEMA_VERSION))
        return errors, warnings
    if cfg.get('status') not in STATUSES:
        errors.append('status must be one of ' + ', '.join(STATUSES))
    for pid in cfg.get('profiles', []):
        if known_profiles and pid not in known_profiles:
            errors.append('Unknown profile: ' + pid)
    for comp in cfg.get('components', []):
        if not isinstance(comp, dict) or not comp.get('path'):
            errors.append('Each component needs a path')
            continue
        for pid in comp.get('profiles', []):
            if known_profiles and pid not in known_profiles:
                errors.append('Unknown profile in component %s: %s' % (comp['path'], pid))
    perms = cfg.get('permissions', {})
    for key in ('push', 'create_pr', 'merge', 'deploy_prod'):
        if not isinstance(perms.get(key), bool):
            errors.append('permissions.%s must be true/false' % key)
    methods = cfg.get('approval', {}).get('methods', [])
    if not methods or set(methods) - {'pr_review', 'signed_commit'}:
        errors.append('approval.methods must be a non-empty subset of pr_review, signed_commit')
    tools = cfg.get('tools', [])
    if set(tools) - set(TOOLS):
        errors.append('Unknown tools: ' + ', '.join(sorted(set(tools) - set(TOOLS))))
    approvers = cfg.get('approvers', {})
    for key in APPROVER_KEYS:
        value = approvers.get(key, [])
        if not isinstance(value, list) or any(not isinstance(v, str) or not v.strip() for v in value):
            errors.append('approvers.%s must be a list of account names' % key)
    missing = [g for g in GATES if not approvers.get(g)]
    if missing:
        msg = 'No approvers for gates: ' + ', '.join(missing)
        (errors if cfg.get('status') == 'configured' else warnings).append(msg)
    if cfg.get('policy', {}).get('unscoped_source_changes', 'fail') not in ('fail', 'warn'):
        errors.append('policy.unscoped_source_changes must be fail or warn')
    retry = cfg.get('policy', {}).get('max_retry')
    if type(retry) is not int or retry < 0:
        errors.append('policy.max_retry must be a non-negative integer')
    if cfg.get('policy', {}).get('required_human_approval') is not True:
        errors.append('policy.required_human_approval must stay true')
    for key, value in cfg.get('commands', {}).items():
        if value is not None and (not isinstance(value, str) or not value.strip()):
            errors.append('commands.%s must be a command string or null' % key)
    tel = cfg.get('telemetry', {})
    if tel.get('viewers') not in ('owner', 'approvers', 'team'):
        errors.append('telemetry.viewers must be owner, approvers or team')
    cov = cfg.get('coverage', {})
    if not isinstance(cov.get('diff_min', 0), (int, float)) or not 0 <= cov.get('diff_min', 0) <= 100:
        errors.append('coverage.diff_min must be 0..100')
    if cfg.get('secret_scan', {}).get('network_verification') not in (False, True):
        errors.append('secret_scan.network_verification must be true/false')
    return errors, warnings


def save_project(instance, cfg):
    write_json(instance.project_file, cfg)


def load_project(instance, auto_draft=True, notify=print):
    """Load project.json. PORT-10 / I6: when missing, write an `unconfigured` draft and say so."""
    if instance.exists():
        cfg = instance.load()
        if not isinstance(cfg, dict):
            raise AiSdlcError('.ai-sdlc/project.json must be a JSON object')
        return cfg
    if not auto_draft:
        raise AiSdlcError('No .ai-sdlc/project.json; run `ai-sdlc init`')
    from .detect import detect
    cfg = default_project(detect(instance.root))
    save_project(instance, cfg)
    if notify:
        notify('ai-sdlc: created draft .ai-sdlc/project.json (status: unconfigured). '
               'Checks only warn until a human approves the configuration; run `ai-sdlc init` '
               'for adapters, CI and survey.')
    return cfg


def is_configured(cfg):
    return cfg.get('status') in ('configured', 'upgrading')
