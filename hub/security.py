"""Deployment boundaries: mounted secrets, OAuth introspection and bounded traffic."""
from collections import OrderedDict
import base64
import json
import math
import os
from pathlib import Path
import threading
import time
import urllib.request
from urllib.parse import urlencode, urlsplit
from .store import DomainError


def secret(name, default=''):
    path = os.environ.get(name + '_FILE')
    if path:
        file = Path(path)
        if file.is_symlink() or not file.is_file() or file.stat().st_size > 65536:
            raise ValueError('Invalid mounted secret file: ' + name)
        return file.read_text().strip()
    return os.environ.get(name, default)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        raise ValueError('Identity endpoint redirects refused')


class IntrospectionIdentity:
    """IdP verifies access tokens. Server config, never token claims, grants Hub roles."""
    def __init__(self, config, client_secret):
        self.config = config
        self.client_secret = client_secret
        endpoint = urlsplit(config['endpoint'])
        if endpoint.scheme != 'https' or endpoint.username or endpoint.password or endpoint.fragment:
            raise ValueError('OAuth introspection endpoint requires a fixed HTTPS URL')
        if not config.get('issuer') or not config.get('audience') or not config.get('client_id') or not client_secret:
            raise ValueError('Incomplete identity configuration')
        for grant in config.get('grants', {}).values():
            if grant.get('role') not in {'reviewer','developer','agent','runner','release','integrator','admin'}:
                raise ValueError('Invalid identity grant')
            if not grant.get('project_id') or (grant['project_id'] == '*' and grant['role'] != 'admin'):
                raise ValueError('Explicit project grant required')

    def authenticate(self, token):
        if not isinstance(token, str) or not 1 <= len(token) <= 8192:
            raise DomainError('Invalid access token.', 401)
        basic = base64.b64encode((self.config['client_id'] + ':' + self.client_secret).encode()).decode()
        request = urllib.request.Request(self.config['endpoint'],
            data=urlencode({'token': token, 'token_type_hint': 'access_token'}).encode(),
            headers={'Authorization': 'Basic ' + basic, 'Content-Type': 'application/x-www-form-urlencoded'})
        try:
            with urllib.request.build_opener(NoRedirect()).open(request, timeout=10) as response:
                raw = response.read(65537)
                if len(raw) > 65536: raise ValueError('Identity response too large')
                claims = json.loads(raw)
        except Exception:
            raise DomainError('Identity provider không xác minh được access token.', 401) from None
        if not isinstance(claims,dict): raise DomainError('Invalid introspection response.',401)
        audience = claims.get('aud', [])
        if isinstance(audience, str): audience = [audience]
        expires = claims.get('exp')
        not_before = claims.get('nbf',0)
        if (claims.get('active') is not True or claims.get('iss') != self.config['issuer']
            or not isinstance(audience,list) or self.config['audience'] not in audience
            or type(expires) not in {int,float} or not math.isfinite(expires)
            or type(not_before) not in {int,float} or not math.isfinite(not_before)
            or expires <= time.time() or not_before > time.time()):
            raise DomainError('Access token issuer/audience/time không hợp lệ.', 401)
        # Stable issuer-qualified subjects avoid merging identities across providers.
        subject = claims.get('sub')
        if not isinstance(subject,str) or not 1<=len(subject)<=256:
            raise DomainError('Invalid identity subject.',401)
        grant = self.config.get('grants', {}).get(subject)
        if not grant: raise DomainError('Identity chưa được cấp role/project.', 403)
        return {'subject': subject, **grant}


class RateLimiter:
    def __init__(self, limit=120, window=60, max_keys=10000):
        self.limit, self.window, self.max_keys = limit, window, max_keys
        self.entries = OrderedDict()
        self.lock = threading.Lock()

    def check(self, key, now=None):
        now = time.monotonic() if now is None else now
        with self.lock:
            while self.entries and next(iter(self.entries.values()))[0] + self.window <= now:
                self.entries.popitem(last=False)
            start, count = self.entries.get(key, (now, 0))
            if start + self.window <= now:
                start, count = now, 0
                self.entries.pop(key,None)
            if count >= self.limit: raise DomainError('Request rate limit exceeded.', 429)
            # Do not evict active keys and reopen their quota under a flood.
            if key not in self.entries and len(self.entries) >= self.max_keys:
                raise DomainError('Request limiter capacity exceeded.', 429)
            self.entries[key] = (start, count + 1)
