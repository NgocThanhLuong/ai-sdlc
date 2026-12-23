"""Minimal GitHub REST access for CI checks (stdlib urllib). Read-only; uses GITHUB_TOKEN from the CI env."""
import json
import os
import urllib.error
import urllib.request

API = os.environ.get('GITHUB_API_URL', 'https://api.github.com')


class Unavailable(Exception):
    pass


def context():
    """PR context from GitHub Actions, or None outside a pull request event."""
    event_path = os.environ.get('GITHUB_EVENT_PATH')
    repo = os.environ.get('GITHUB_REPOSITORY')
    if not event_path or not repo or not os.path.isfile(event_path):
        return None
    with open(event_path, encoding='utf-8') as handle:
        event = json.load(handle)
    pr = event.get('pull_request')
    if not pr:
        return {'repo': repo, 'pr': None, 'event': os.environ.get('GITHUB_EVENT_NAME')}
    return {'repo': repo, 'pr': pr['number'], 'head_sha': pr['head']['sha'], 'author': pr['user']['login'],
            'event': os.environ.get('GITHUB_EVENT_NAME')}


def _get(path):
    token = os.environ.get('GITHUB_TOKEN') or os.environ.get('GH_TOKEN')
    if not token:
        raise Unavailable('GITHUB_TOKEN not set; pass it to the ai-sdlc CI step')
    req = urllib.request.Request(API + path, headers={'Authorization': 'Bearer ' + token,
                                                      'Accept': 'application/vnd.github+json',
                                                      'X-GitHub-Api-Version': '2022-11-28',
                                                      'User-Agent': 'ai-sdlc-ci'})
    try:
        with urllib.request.urlopen(req, timeout=20) as resp:
            return json.loads(resp.read().decode('utf-8'))
    except urllib.error.HTTPError as exc:
        raise Unavailable('GitHub API %s returned %s' % (path, exc.code))
    except urllib.error.URLError as exc:
        raise Unavailable('GitHub API unreachable: %s' % exc)


def approving_reviewers(ctx):
    """Logins whose latest review on the PR is APPROVED and was made on the current head commit."""
    reviews, page = [], 1
    while True:
        batch = _get('/repos/%s/pulls/%s/reviews?per_page=100&page=%d' % (ctx['repo'], ctx['pr'], page))
        reviews += batch
        if len(batch) < 100:
            break
        page += 1
    latest = {}
    for r in reviews:
        login = (r.get('user') or {}).get('login')
        if login and r.get('state') in ('APPROVED', 'CHANGES_REQUESTED', 'DISMISSED'):
            latest[login.lower()] = r
    return {login for login, r in latest.items() if r['state'] == 'APPROVED' and r.get('commit_id') == ctx['head_sha']}


def permission(ctx, login):
    data = _get('/repos/%s/collaborators/%s/permission' % (ctx['repo'], login))
    return data.get('role_name') or data.get('permission')


# --- setup-github (human-only; run by a repository admin with `gh` signed in) ---

REQUIRED_CHECK = 'ai-sdlc'


def protection_payload(existing=None, check=REQUIRED_CHECK):
    """Branch protection that adds the ai-sdlc required check and CODEOWNERS review, keeping what is already set
    (other required checks, a higher review count, admin enforcement, push restrictions)."""
    existing = existing or {}
    checks = (existing.get('required_status_checks') or {})
    contexts = list(checks.get('contexts') or [])
    for item in checks.get('checks') or []:
        if item.get('context') and item['context'] not in contexts:
            contexts.append(item['context'])
    if check not in contexts:
        contexts.append(check)
    reviews = existing.get('required_pull_request_reviews') or {}
    restrictions = existing.get('restrictions')
    if restrictions:
        restrictions = {'users': [u['login'] for u in restrictions.get('users', [])],
                        'teams': [t['slug'] for t in restrictions.get('teams', [])],
                        'apps': [a['slug'] for a in restrictions.get('apps', [])]}

    def enabled(key):
        value = existing.get(key)
        return bool(value.get('enabled')) if isinstance(value, dict) else bool(value)

    return {
        'required_status_checks': {'strict': bool(checks.get('strict', True)), 'contexts': contexts},
        'enforce_admins': enabled('enforce_admins'),
        'required_pull_request_reviews': {
            'require_code_owner_reviews': True,
            'required_approving_review_count': max(1, int(reviews.get('required_approving_review_count') or 0)),
            'dismiss_stale_reviews': bool(reviews.get('dismiss_stale_reviews', True)),
            'require_last_push_approval': bool(reviews.get('require_last_push_approval', False)),
        },
        'restrictions': restrictions or None,
        'required_linear_history': enabled('required_linear_history'),
        'allow_force_pushes': enabled('allow_force_pushes'),
        'allow_deletions': enabled('allow_deletions'),
        'required_signatures': None,
    }


def setup_github(root, branch=None, dry_run=False, run=None, out=print):
    """Turn on branch protection for the default branch through `gh` (the person's own login).
    Returns the payload sent (or that would be sent)."""
    from .util import AiSdlcError, run as default_run, which
    run = run or default_run
    if run is default_run and not which('gh'):
        raise AiSdlcError('`gh` is not installed; install GitHub CLI and run `gh auth login` first')
    info = run(['gh', 'repo', 'view', '--json', 'nameWithOwner,defaultBranchRef,viewerPermission'], root)
    if info.returncode != 0:
        raise AiSdlcError('gh repo view failed: %s' % info.stderr.strip())
    repo = json.loads(info.stdout)
    if repo.get('viewerPermission') not in ('ADMIN', 'MAINTAIN'):
        raise AiSdlcError('You need admin or maintain permission on %s (you have %s)'
                          % (repo.get('nameWithOwner'), repo.get('viewerPermission')))
    branch = branch or (repo.get('defaultBranchRef') or {}).get('name') or 'main'
    endpoint = 'repos/%s/branches/%s/protection' % (repo['nameWithOwner'], branch)
    current = run(['gh', 'api', endpoint], root)
    existing = json.loads(current.stdout) if current.returncode == 0 and current.stdout.strip() else {}
    payload = protection_payload(existing)
    out('%s %s: required check `%s`, CODEOWNERS review, %d approving review(s)' % (
        'would protect' if dry_run else 'protecting', '%s@%s' % (repo['nameWithOwner'], branch), REQUIRED_CHECK,
        payload['required_pull_request_reviews']['required_approving_review_count']))
    if dry_run:
        out(json.dumps(payload, indent=2))
        return payload
    result = run(['gh', 'api', '--method', 'PUT', endpoint, '-H', 'Accept: application/vnd.github+json',
                  '--input', '-'], root, input_text=json.dumps(payload))
    if result.returncode != 0:
        raise AiSdlcError('gh api PUT %s failed: %s' % (endpoint, (result.stderr or result.stdout).strip()))
    return payload
