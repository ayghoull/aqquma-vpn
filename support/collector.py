"""Private AQQUMA diagnostics inbox. The HTTPS edge can only submit reports."""

import hmac
import json
import os
import re
import tempfile
import time
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from diagnostics_access import ACCESS, REPORT_ID, valid

PORT = 9109
ENDPOINT = "/desktop/diagnostics-v1"
MAX_BYTES = 16_384
MAX_REPORTS = 500
RETENTION = 14 * 24 * 3600
LEGACY_KEY = re.compile(r"[0-9a-fA-F]{64}")
VERSION = re.compile(r"[0-9]{1,6}(?:\.[0-9]{1,6}){2}(?:[-+][0-9A-Za-z.-]{1,24})?")
CODES = {
    "core_ready", "exit_verified", "check_unreachable", "outbound_timeout",
    "dns_timeout", "handshake_error", "connection_reset", "connection_refused",
    "core_start_error", "core_exit", "recovery_scheduled", "recovery_exhausted",
    "outage_confirmed", "network_unavailable", "other_error",
}
PATHS = {"direct", "vless", "xray_bridge", "hysteria2", "dns", "other"}
PROTOCOLS = {"auto", "vless", "vless_reality", "hysteria2", "vmess", "trojan", "shadowsocks"}


def matching(value, pattern):
    return isinstance(value, str) and pattern.fullmatch(value) is not None


def one_of(value, choices):
    return isinstance(value, str) and value in choices


def valid_event(event):
    return (
        isinstance(event, dict)
        and event.keys() == {"session", "time", "code", "path"}
        and type(event["session"]) is int and 0 <= event["session"] < 2**64
        and type(event["time"]) is int and 0 <= event["time"] <= int(time.time()) + 3600
        and one_of(event["code"], CODES)
        and one_of(event["path"], PATHS)
    )


def valid_report(report):
    if not isinstance(report, dict) or report.keys() != {
        "schema", "id", "app", "sing_box", "xray", "mode", "routing", "status",
        "verified", "auto_reconnect", "protocol", "country", "events",
    }:
        return False
    return (
        type(report["schema"]) is int and report["schema"] == 1
        and matching(report["id"], REPORT_ID)
        and matching(report["app"], VERSION)
        and (report["sing_box"] is None or matching(report["sing_box"], VERSION))
        and (report["xray"] is None or matching(report["xray"], VERSION))
        and one_of(report["mode"], {"tun", "proxy"})
        and one_of(report["routing"], {"smart", "global", "blocked"})
        and one_of(report["status"], {"disconnected", "connecting", "connected", "disconnecting", "error"})
        and type(report["verified"]) is bool and type(report["auto_reconnect"]) is bool
        and (report["protocol"] is None or one_of(report["protocol"], PROTOCOLS))
        and (report["country"] is None or matching(report["country"], re.compile(r"[A-Z]{2}")))
        and isinstance(report["events"], list) and len(report["events"]) <= 48
        and all(valid_event(event) for event in report["events"])
    )


class Inbox(HTTPServer):
    def __init__(self, address, directory, token_digest, access_key):
        self.directory = directory
        self.token_digest = token_digest
        self.access_key = access_key
        self.next_cleanup = 0
        super().__init__(address, Handler)

    def get_request(self):
        connection, address = super().get_request()
        connection.settimeout(4)
        return connection, address

    def handle_error(self, _request, _client_address):
        # Host addresses and individual payloads do not enter service logs.
        print("Не удалось обработать запрос диагностики", flush=True)

    def service_actions(self):
        if time.monotonic() >= self.next_cleanup:
            self.next_cleanup = time.monotonic() + 60
            self.prune()

    def prune(self):
        cutoff = time.time() - RETENTION
        reports = []
        for path in self.directory.iterdir():
            if path.name.startswith(".incoming-"):
                path.unlink(missing_ok=True)
            elif path.suffix == ".json" and REPORT_ID.fullmatch(path.stem):
                modified = path.stat().st_mtime
                if modified < cutoff:
                    path.unlink(missing_ok=True)
                else:
                    reports.append((modified, path))
        reports.sort(reverse=True)
        for _, path in reports[MAX_REPORTS:]:
            path.unlink(missing_ok=True)

    def save(self, report):
        target = self.directory / f"{report['id']}.json"
        if target.exists():
            return
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", prefix=".incoming-", dir=self.directory, delete=False
        ) as staged:
            json.dump({"received_at": int(time.time()), "report": report}, staged, separators=(",", ":"))
        os.replace(staged.name, target)
        self.prune()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, _format, *_args):
        pass

    def reply(self, status):
        self.send_response(status)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self):
        self.reply(404)

    do_HEAD = do_GET

    def do_POST(self):
        if self.path != ENDPOINT:
            return self.reply(404)
        header = self.headers.get("Authorization", "")
        token = header.removeprefix("Bearer ") if header.startswith("Bearer ") else ""
        legacy = LEGACY_KEY.fullmatch(token) and hmac.compare_digest(
            sha256(token.encode()).digest(), self.server.token_digest
        )
        if not legacy and not ACCESS.fullmatch(token):
            return self.reply(401)
        if self.headers.get_content_type() != "application/json" or self.headers.get("Transfer-Encoding"):
            return self.reply(415)
        length = self.headers.get("Content-Length", "")
        if not length.isascii() or not length.isdecimal() or len(length) > 6:
            return self.reply(411)
        length = int(length)
        if not 1 <= length <= MAX_BYTES:
            return self.reply(413)
        try:
            data = self.rfile.read(length)
            report = json.loads(data)
        except (ValueError, RecursionError, TimeoutError):
            return self.reply(400)
        if len(data) != length or not valid_report(report):
            return self.reply(400)
        if not legacy and not valid(self.server.access_key, report["id"], token):
            return self.reply(401)
        self.server.save(report)
        self.reply(204)


if __name__ == "__main__":
    credential = Path(os.environ["CREDENTIALS_DIRECTORY"]) / "upload.sha256"
    digest = bytes.fromhex(credential.read_text().strip())
    if len(digest) != sha256().digest_size:
        raise SystemExit("Некорректная конфигурация ключа диагностики")
    key = credential.with_name("diagnostics-access.key").read_bytes()
    if len(key) != 32:
        raise SystemExit("Некорректная конфигурация доступа к диагностике")
    Inbox(("127.0.0.1", PORT), Path(os.environ["STATE_DIRECTORY"]), digest, key).serve_forever()
