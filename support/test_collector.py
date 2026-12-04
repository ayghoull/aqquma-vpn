import json
import time
import threading
import unittest
from hashlib import sha256
from http.client import HTTPConnection
from pathlib import Path
from tempfile import TemporaryDirectory

from collector import ENDPOINT, Inbox
from diagnostics_access import LIFETIME, issue, valid

LEGACY_KEY = "ab" * 32
ACCESS_KEY = b"x" * 32


def synthetic_report():
    return {
        "schema": 1, "id": "00000000-0000-4000-8000-000000000001", "app": "0.9.0",
        "sing_box": "1.14.6", "xray": "26.11.9", "mode": "tun", "routing": "smart",
        "status": "error", "verified": False, "auto_reconnect": True, "protocol": "vless_reality",
        "country": "SE", "events": [{"session": 1, "time": 1, "code": "outbound_timeout", "path": "vless"}],
    }


class CollectorTest(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.directory = Path(tmp.name)
        server = Inbox(("127.0.0.1", 0), self.directory, sha256(LEGACY_KEY.encode()).digest(), ACCESS_KEY)
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        self.addCleanup(server.server_close)
        self.addCleanup(worker.join, 5)
        self.addCleanup(server.shutdown)
        self.port = server.server_port

    def request(self, method="POST", key=LEGACY_KEY, report=None, path=ENDPOINT):
        conn = HTTPConnection("127.0.0.1", self.port, timeout=5)
        try:
            headers = {"Content-Type": "application/json"}
            if key is not None:
                headers["Authorization"] = f"Bearer {key}"
            conn.request(method, path, body=None if report is None else json.dumps(report), headers=headers)
            return conn.getresponse().status
        finally:
            conn.close()

    def test_authentication_schema_and_retry(self):
        report = synthetic_report()
        self.assertEqual(self.request("GET"), 404)
        self.assertEqual(self.request(key=None, report=report), 401)
        self.assertEqual(self.request(key="wrong", report=report), 401)
        self.assertEqual(self.request(report={**report, "raw": "secret.example"}), 400)
        self.assertEqual(self.request(report={**report, "mode": ["tun"]}), 400)
        self.assertEqual(self.request(report={**report, "events": [{"path": "secret.example"}]}), 400)
        self.assertEqual(self.request(report={**report, "app": "x" * 132000}), 413)
        self.assertEqual(self.request(report=report), 204)
        self.assertEqual(self.request(report=report), 204)
        saved, = self.directory.glob("*.json")
        self.assertEqual(json.loads(saved.read_text())["report"], report)

    def test_scoped_report_access(self):
        report = synthetic_report()
        report_id = report["id"]
        second = {**report, "id": "00000000-0000-4000-8000-000000000002"}
        token = issue(ACCESS_KEY, report_id)
        expired = issue(ACCESS_KEY, report_id, now=int(time.time()) - LIFETIME - 1)
        self.assertEqual(self.request(report=report, key=expired), 401)
        self.assertEqual(self.request(report=second, key=token), 401)
        self.assertEqual(self.request(report=report, key=issue(b"other", report_id)), 401)
        self.assertEqual(self.request(report=report, key=token), 204)
        self.assertEqual(self.request(report=report, key=token), 204)
        saved, = self.directory.glob("*.json")
        self.assertEqual(json.loads(saved.read_text())["report"], report)
        self.assertFalse(valid(ACCESS_KEY, report_id, issue(ACCESS_KEY, report_id, now=200), now=100))

    def test_detailed_report_accepts_sanitized_rows(self):
        report = synthetic_report()
        row = dict(session=1, id=1, time=1, domain="yandex.ru", port=443, path="tun_probe",
                   transport=None, rule=None, error="connection_reset", httpStatus=None)
        report.update(schema=2, details=dict(tun_stack="gvisor", application_rules="off", connections=[row]))
        for field in ("destination", "processPath", "url"):
            row[field] = "private"
            self.assertEqual(self.request(report=report), 400)
            del row[field]
        self.assertEqual(self.request(report=report), 204)


if __name__ == "__main__":
    unittest.main()
