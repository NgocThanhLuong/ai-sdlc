"""Local evidence signatures. External anchors are needed against database replacement."""
import hashlib
import hmac
from .store import digest, DomainError


def sign(payload, key):
    if not isinstance(key, str) or len(key) < 32:
        raise ValueError('Signing key must contain at least 32 characters')
    hashed = digest(payload)
    return {'algorithm': 'hmac-sha256', 'key_id': hashlib.sha256(key.encode()).hexdigest()[:16],
            'payload_digest': hashed, 'signature': hmac.new(key.encode(), hashed.encode(), hashlib.sha256).hexdigest()}


def verify(payload, envelope, key):
    expected = sign(payload, key)
    if not isinstance(envelope, dict) or any(not isinstance(envelope.get(k), str)
            or not hmac.compare_digest(envelope[k], value) for k, value in expected.items()):
        raise DomainError('Evidence signature không hợp lệ.', 409)
    return True
