"""Exact AQQUMA HTTPS route to the loopback-only collector."""

import http.client
import re

ENDPOINT = "/desktop/diagnostics-v1"


def handles(request):
    return (
        request.path == ENDPOINT
        and request.headers.get("Host", "").lower().split(":", 1)[0] == "aqquma.online"
    )


def submit(request):
    auth = request.headers.get("Authorization", "")
    if not re.fullmatch(r"Bearer [0-9a-fA-F]{64}", auth):
        return request.reply(401, "")
    size = request.headers.get("Content-Length", "")
    if request.headers.get_content_type() != "application/json" or request.headers.get("Transfer-Encoding"):
        return request.reply(415, "")
    if not re.fullmatch(r"[0-9]{1,6}", size):
        return request.reply(411, "")
    length = int(size)
    if not 1 <= length <= 16384:
        return request.reply(413, "")
    conn = http.client.HTTPConnection("127.0.0.1", 9109, timeout=5)
    try:
        body = request.rfile.read(length)
        if len(body) != length:
            return request.reply(400, "")
        conn.request("POST", ENDPOINT, body, {"Authorization": auth, "Content-Type": "application/json"})
        response = conn.getresponse()
        status = response.status if response.status in (204, 400, 401, 413, 415) else 503
    except (OSError, http.client.HTTPException):
        status = 503
    finally:
        conn.close()
    return request.reply(status, "", extra={"Cache-Control": "no-store"})
