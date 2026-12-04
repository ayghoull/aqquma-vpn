import json
import threading
import unittest
from hashlib import sha256
from http.client import HTTPConnection
from pathlib import Path
from tempfile import TemporaryDirectory

from collector import ENDPOINT, Inbox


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
        server = Inbox(("127.0.0.1", 0), self.directory, sha256(b"test-key").digest())
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        self.addCleanup(server.server_close)
        self.addCleanup(worker.join, 5)
        self.addCleanup(server.shutdown)
        self.port = server.server_port

    def request(self, method="POST", key="test-key", report=None, path=ENDPOINT):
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
        self.assertEqual(self.request(report={**report, "app": "x" * 17000}), 413)
        self.assertEqual(self.request(report=report), 204)
        self.assertEqual(self.request(report=report), 204)
        saved, = self.directory.glob("*.json")
        self.assertEqual(json.loads(saved.read_text())["report"], report)


if __name__ == "__main__":
    unittest.main()
