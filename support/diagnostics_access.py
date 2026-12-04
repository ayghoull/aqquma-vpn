"""Short-lived upload authorization for a single report."""

import hmac
import re
import time

REPORT_ID = re.compile(r"[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}")
ACCESS = re.compile(r"r1\.([0-9]{1,12})\.([0-9a-f]{64})")
LIFETIME = 600


def signature(key, report_id, expiry):
    message = f"aqquma:desktop:diagnostics:v1:{report_id}:{expiry}".encode()
    return hmac.digest(key, message, "sha256").hex()


def issue(key, report_id, now=None):
    expiry = str(int(time.time() if now is None else now) + LIFETIME)
    return f"r1.{expiry}.{signature(key, report_id, expiry)}"


def valid(key, report_id, token, now=None):
    match = ACCESS.fullmatch(token)
    if not match:
        return False
    expiry, mac = match.groups()
    now = int(time.time() if now is None else now)
    return now <= int(expiry) <= now + LIFETIME and hmac.compare_digest(
        mac, signature(key, report_id, expiry)
    )
