"""Install the isolated inbox and its exact path in the AQQUMA web service."""

import json
import os
import re
import secrets
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

SOURCE = Path(__file__).resolve().parent
UNIT = "aqquma-diagnostics.service"
WEB = Path("/opt/vpn-web/server.py")
ADMIT = "    def do_POST(self):\n        if not self.admit():return\n"
ROUTE = """        if vpn_desktop_diagnostics.handles(self):
            return vpn_desktop_diagnostics.submit(self)
"""
SUBSCRIPTION_CHECK = """                if result.get('error'):
                    message=result['message']
"""
ACCESS = """                report_id=vpn_desktop_diagnostics.requested_report(self,head)
                if report_id:
                    if result.get('error'):
                        return self.reply(403,'',extra={'x-subscription-error':result['error']},head=True)
                    return vpn_desktop_diagnostics.grant(self,token,report_id,vpn_security.allow)
"""
WEB_CREDENTIAL = "[Service]\nLoadCredential=diagnostics-access.key:/etc/aqquma-diagnostics/access.key\n"


def command(*args):
    result = subprocess.run(args, capture_output=True, timeout=30, check=False)
    if result.returncode:
        raise RuntimeError(f"Сбой {args[0]} {args[1]} ({result.returncode})")
    return result.stdout.decode().strip()


def replace_web(data, meta):
    with tempfile.NamedTemporaryFile(dir=WEB.parent, delete=False) as file:
        file.write(data)
    os.chown(file.name, meta.st_uid, meta.st_gid)
    os.chmod(file.name, meta.st_mode & 0o777)
    os.replace(file.name, WEB)


def status(method, path):
    return command(
        "curl", "--silent", "--max-time", "10", "--output", "/dev/null", "--write-out",
        "%{http_code}", "--request", method, "https://aqquma.online" + path,
    )


def main():
    original = WEB.read_bytes()
    meta = WEB.stat()
    text = original.decode()
    import_line = "from http.server import ThreadingHTTPServer,BaseHTTPRequestHandler\n"
    if text.count(ADMIT) != 1 or text.count(import_line) != 1 or text.count(SUBSCRIPTION_CHECK) != 1:
        raise RuntimeError("Конфигурация веб-сервиса отличается от ожидаемой")
    if ROUTE not in text:
        text = text.replace(import_line, import_line + "import vpn_desktop_diagnostics\n", 1)
        text = text.replace(ADMIT, ADMIT + ROUTE, 1)
    candidate = text if ACCESS in text else text.replace(SUBSCRIPTION_CHECK, ACCESS + SUBSCRIPTION_CHECK, 1)
    compile(candidate, str(WEB), "exec")
    bridge = (SOURCE / "vpn_desktop_diagnostics.py").read_bytes()
    compile(bridge, "vpn_desktop_diagnostics.py", "exec")
    lib = Path("/usr/local/lib/aqquma-diagnostics")
    lib.mkdir(mode=0o755, exist_ok=True)
    private = Path("/etc/aqquma-diagnostics")
    private.mkdir(mode=0o700, exist_ok=True)
    key = private / "upload.sha256"
    if not key.exists():
        digest = (SOURCE / "upload.sha256").read_text().strip()
        if not re.fullmatch(r"[a-f0-9]{64}", digest):
            raise RuntimeError("Некорректный отпечаток ключа")
        with key.open("xb") as file:
            os.chmod(key, 0o600)
            file.write(digest.encode())

    access = private / "access.key"
    if not access.exists():
        with access.open("xb") as file:
            os.chmod(access, 0o600)
            file.write(secrets.token_bytes(32))

    dropin = Path("/etc/systemd/system/vpn-web.service.d/diagnostics-access.conf")
    dropin.parent.mkdir(parents=True, exist_ok=True)
    changes = {
        lib / "collector.py": (SOURCE / "collector.py").read_bytes(),
        lib / "diagnostics_access.py": (SOURCE / "diagnostics_access.py").read_bytes(),
        Path("/etc/systemd/system") / UNIT: (SOURCE / UNIT).read_bytes(),
        WEB.with_name("vpn_desktop_diagnostics.py"): bridge,
        WEB.with_name("diagnostics_access.py"): (SOURCE / "diagnostics_access.py").read_bytes(),
        dropin: WEB_CREDENTIAL.encode(),
    }
    backups = Path("/var/backups/aqquma-diagnostics")
    backups.mkdir(mode=0o700, exist_ok=True)
    backup = Path(tempfile.mkdtemp(prefix="access-", dir=backups))
    for i, file in enumerate([WEB, *changes]):
        if file.exists():
            shutil.copy2(file, backup / str(i))
    (backup / "paths.json").write_text(json.dumps([str(p) for p in [WEB, *changes]]))

    xray = command("systemctl", "show", "xray", "-p", "MainPID", "--value")
    try:
        for path, data in changes.items():
            path.write_bytes(data)
            os.chmod(path, 0o644)
        replace_web(candidate.encode(), meta)
        command("systemctl", "daemon-reload")
        command("systemctl", "enable", UNIT)
        command("systemctl", "restart", UNIT)
        command("systemctl", "restart", "vpn-web")
        path = "/desktop/diagnostics-v1"
        observed = ()
        for _ in range(6):
            observed = (status("GET", path), status("POST", path), status("GET", "/"))
            if observed == ("404", "401", "200"):
                break
            time.sleep(0.5)
        else:
            raise RuntimeError(f"Проверка изоляции входа не прошла: {observed}")
        command("systemctl", "is-active", UNIT, "vpn-web", "caddy", "xray")
    except Exception:
        replace_web(original, meta)
        for i, path in enumerate(changes, start=1):
            saved = backup / str(i)
            if saved.exists():
                shutil.copy2(saved, path)
            else:
                path.unlink(missing_ok=True)
        command("systemctl", "daemon-reload")
        command("systemctl", "restart", "vpn-web")
        if (Path("/etc/systemd/system") / UNIT).exists():
            command("systemctl", "restart", UNIT)
        raise
    xray_after = command("systemctl", "show", "xray", "-p", "MainPID", "--value")
    print(json.dumps({"deployed": True, "public_read": False, "unauthorized_post": False, "same_xray_process": xray == xray_after}))


if __name__ == "__main__":
    main()
