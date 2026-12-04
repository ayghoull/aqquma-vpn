"""Install the isolated inbox and its exact path in the AQQUMA web service."""

import json
import os
import re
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
    if text.count(ADMIT) != 1 or text.count(import_line) != 1 or "vpn_desktop_diagnostics" in text:
        raise RuntimeError("Конфигурация веб-сервиса отличается от ожидаемой")
    candidate = text.replace(import_line, import_line + "import vpn_desktop_diagnostics\n", 1)
    candidate = candidate.replace(ADMIT, ADMIT + ROUTE, 1)
    compile(candidate, str(WEB), "exec")
    bridge = (SOURCE / "vpn_desktop_diagnostics.py").read_bytes()
    compile(bridge, "vpn_desktop_diagnostics.py", "exec")
    digest = (SOURCE / "upload.sha256").read_text().strip()
    if not re.fullmatch(r"[a-f0-9]{64}", digest):
        raise RuntimeError("Некорректный отпечаток ключа")
    backup = Path("/var/backups/aqquma-diagnostics")
    backup.mkdir(mode=0o700, exist_ok=True)
    before = backup / "server.py.before"
    if not before.exists():
        before.write_bytes(original)
    elif before.read_bytes() != original:
        raise RuntimeError("Веб-сервис изменился после резервной копии")

    lib = Path("/usr/local/lib/aqquma-diagnostics")
    lib.mkdir(mode=0o755, exist_ok=True)
    private = Path("/etc/aqquma-diagnostics")
    private.mkdir(mode=0o700, exist_ok=True)
    key = private / "upload.sha256"
    if not key.exists():
        with key.open("xb") as file:
            os.chmod(key, 0o600)
            file.write(digest.encode())
    elif key.read_text().strip() != digest:
        raise RuntimeError("Ключ уже настроен. Установка его не меняет.")
    shutil.copyfile(SOURCE / "collector.py", lib / "collector.py")
    shutil.copyfile(SOURCE / UNIT, Path("/etc/systemd/system") / UNIT)
    module = WEB.with_name("vpn_desktop_diagnostics.py")
    if module.exists() and module.read_bytes() != bridge:
        raise RuntimeError("Модуль маршрута уже существует")
    module.write_bytes(bridge)
    os.chmod(module, 0o644)
    command("systemctl", "daemon-reload")
    command("systemctl", "enable", "--now", UNIT)
    xray = command("systemctl", "show", "xray", "-p", "MainPID", "--value")
    replace_web(candidate.encode(), meta)
    try:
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
        command("systemctl", "restart", "vpn-web")
        raise
    xray_after = command("systemctl", "show", "xray", "-p", "MainPID", "--value")
    print(json.dumps({"deployed": True, "public_read": False, "unauthorized_post": False, "same_xray_process": xray == xray_after}))


if __name__ == "__main__":
    main()
