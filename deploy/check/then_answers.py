"""Black-box checks for the house and Caddy on the machine where they are running."""
import http.client
import json
import secrets
import socket
import ssl
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from security.run_program import run_program

NAME = "home.example.com"
LOOP = "127.0.0.1"
WRONG = "wrong.example"
SPOOF = "192.0.2.7"
CONTRACT = json.loads((ROOT / "contracts/panel-1.json").read_text())
TLS = None
TLS_ERROR = None


def need(condition, message):
    if not condition:
        raise AssertionError(message)


def show(service):
    result = run_program(["/usr/bin/systemctl", "show", service], timeout=10, text=True,
                         capture_output=True, check=True)
    return dict(line.split("=", 1) for line in result.stdout.splitlines() if "=" in line)


def active(service):
    command = ["/usr/bin/systemctl", "is-active", "--quiet", service]
    return run_program(command, timeout=10).returncode == 0


def request(path, port=443, encrypted=True, extra=()):
    if encrypted and TLS is None:
        raise AssertionError(f"TLS setup: {TLS_ERROR}")
    sock = socket.create_connection((LOOP, port), timeout=4)
    try:
        if encrypted:
            sock = TLS.wrap_socket(sock, server_hostname=NAME)
        lines = [f"GET {path} HTTP/1.1", f"Host: {NAME}", "Connection: close", *extra, "", ""]
        sock.sendall("\r\n".join(lines).encode())
        answer = http.client.HTTPResponse(sock, method="GET")
        answer.begin()
        return answer.status, answer.headers, answer.read()
    finally:
        sock.close()


def check_headers(label, answer):
    headers = answer[1]
    for name, value in CONTRACT["headers"].items():
        got = headers.get_all(name, [])
        need(got == [value], f"{label} {name}: {got!r}")
    for name in CONTRACT["never"]:
        need(not headers.get_all(name, []), f"{label} has forbidden {name}")


def user_and_socket():
    """The house has uid 490 and exactly one loopback TCP listener."""
    pid = show("house.service")["MainPID"]
    status = Path(f"/proc/{pid}/status").read_text()
    uid = {int(part) for line in status.splitlines() if line.startswith("Uid:")
           for part in line.split()[1:]}
    need(uid == {490}, f"uid values were {sorted(uid)}")
    result = run_program(["/usr/bin/ss", "-H", "-l", "-n", "-p", "-t"], timeout=10,
                         text=True, capture_output=True, check=True)
    listeners = [line for line in result.stdout.splitlines() if f"pid={pid}," in line]
    need(len(listeners) == 1 and listeners[0].split()[3] == f"{LOOP}:8080",
         f"house listeners were {listeners!r}")


def unit_bounds():
    """Sixty-four held connections do not push files, threads or memory to the unit limits."""
    opened = []
    try:
        for _ in range(64):
            opened.append(socket.create_connection((LOOP, 8080), timeout=4))
        time.sleep(0.3)
        properties = show("house.service")
        pid = properties["MainPID"]
        status = Path(f"/proc/{pid}/status").read_text()
        threads = int(next(line.split()[1] for line in status.splitlines()
                           if line.startswith("Threads:")))
        group = Path("/sys/fs/cgroup") / properties["ControlGroup"].lstrip("/")
        memory = int((group / "memory.current").read_text())
        used = (len(list(Path(f"/proc/{pid}/fd").iterdir())), threads, memory)
        listed = run_program(["/usr/bin/ss", "-H", "-n", "-p", "-t", "state", "established", "sport", "=", ":8080"],
                             timeout=10, text=True, capture_output=True, check=True).stdout
        held = sum(f"pid={pid}," in line for line in listed.splitlines())
        need(held == len(opened), f"the house holds {held} connections, and not {len(opened)}")
        bounds = tuple(int(properties[name]) for name in ("LimitNOFILE", "TasksMax", "MemoryMax"))
        need(all(value < bound for value, bound in zip(used, bounds, strict=True)),
             f"files, threads, memory: used={used}, bounds={bounds}")
    finally:
        for sock in opened:
            sock.close()


def answers():
    """HTTP statuses, bodies, cache policy and response headers follow the panel contract."""
    panel = Path("/opt/house/now/panel")
    direct = request("/api/", port=8080, encrypted=False)
    api = request("/api/")
    new = request("/new")
    missing = request("/not-present")
    kept = request(CONTRACT["kept_for_a_year"] + "first.js")
    lost = request(CONTRACT["kept_for_a_year"] + "not-present.js")
    need(api[0] == direct[0] == 401, f"API statuses were Caddy={api[0]}, house={direct[0]}")
    need(new[0] == 200 and new[2] == (panel / "new.html").read_bytes(), "/new was not new.html")
    need(missing[0] == 404, f"missing page returned {missing[0]}")
    need(kept[0] == 200 and kept[2] == (panel / "_app/immutable/first.js").read_bytes(),
         "first.js was not served intact")
    own = direct[1].get_all("Cache-Control", [])
    need(len(own) == 1, f"house Cache-Control headers were {own!r}")
    need(api[1].get_all("Cache-Control", []) == own, "Caddy changed the house Cache-Control")
    cache = kept[1].get_all("Cache-Control", [])
    need(len(cache) == 1 and "max-age=31536000" in cache[0].lower().replace(" ", ""),
         f"immutable cache policy was {cache!r}")
    need(lost[0] == 404 and lost[1].get_all("Cache-Control", []) == ["no-cache"],
         f"missing immutable answer was {lost[0]}, {lost[1].get_all('Cache-Control', [])!r}")
    replies = (("api", api), ("new", new), ("404", missing), ("immutable", kept), ("missing immutable", lost))
    for label, reply in replies:
        check_headers(label, reply)


def silent(encrypted, sni, host, port):
    sock = None
    try:
        sock = socket.create_connection((LOOP, port), timeout=3)
        if encrypted:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            context.check_hostname = False
            context.verify_mode = ssl.CERT_NONE
            sock = context.wrap_socket(sock, server_hostname=sni)
        wire = f"GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n".encode()
        sock.sendall(wire)
        return sock.recv(1) == b""
    except (OSError, http.client.HTTPException):
        return True
    finally:
        if sock is not None:
            sock.close()


def foreign_names():
    """Foreign TLS names and Host headers receive no HTTP answer."""
    need(request("/new")[0] == 200, "the right name got no page, so the silence of the others says nothing")
    cases = ((True, WRONG, WRONG, 443), (True, NAME, WRONG, 443), (False, NAME, WRONG, 80))
    for case in cases:
        need(silent(*case), f"an answer arrived for encrypted/sni/host/port={case!r}")


def caddy_log():
    result = run_program(["/usr/bin/journalctl", "--unit=caddy.service", "--no-pager",
                          "--since", "10 minutes ago"], timeout=10, text=True,
                         capture_output=True, check=True)
    text = result.stdout
    for path in Path("/var/log/caddy").glob("**/*"):
        if path.is_file():
            text += path.read_text(errors="replace")
    return text


def log_secrets():
    """Query and cookie values do not occur in Caddy's journal or access files."""
    query = secrets.token_hex(12)
    cookie = secrets.token_hex(12)
    request(f"/api/?q={query}", extra=(f"Cookie: check={cookie}",))
    time.sleep(0.2)
    text = caddy_log()
    need(query not in text and cookie not in text, "Caddy logged the query marker or cookie marker")


def client_address():
    """The house hears one Cave-Address, the one that Caddy has seen, whatever the client says about itself."""
    need(active("house.service"), "house.service was not active")
    listener = socket.socket()
    seen = {}
    thread = None
    run_program(["/usr/bin/systemctl", "stop", "house.service"], timeout=20,
                capture_output=True, check=True)
    try:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind((LOOP, 8080))
        listener.listen(1)
        listener.settimeout(8)

        def serve():
            try:
                conn, _ = listener.accept()
                with conn:
                    conn.settimeout(4)
                    data = b""
                    while b"\r\n\r\n" not in data and len(data) < 65536:
                        part = conn.recv(4096)
                        if not part:
                            break
                        data += part
                    seen["text"] = data.decode("iso-8859-1")
                    conn.sendall(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n")
            except OSError as error:
                seen["error"] = str(error)

        thread = threading.Thread(target=serve, daemon=True)
        thread.start()
        request("/api/", extra=[f"{name}: {SPOOF}" for name in ("Cave-Address", "cave-address", "X-Forwarded-For")])
    finally:
        if thread is not None:
            thread.join(10)
        listener.close()
        run_program(["/usr/bin/systemctl", "start", "house.service"], timeout=20,
                    capture_output=True, check=True)
    need(active("house.service"), "house.service was not active after its restart")
    text = seen.get("text", "")
    told = [line for line in text.split("\r\n") if line.lower().startswith("cave-address:")]
    need(told == [f"Cave-Address: {LOOP}"] and SPOOF not in text,
         f"backend request={text!r}, backend error={seen.get('error')}")


def main():
    global TLS, TLS_ERROR
    if not Path("/run/house-trial").is_file():
        print("no start: deploy/check/on_a_machine.py has not set up this machine")
        return 1
    failures = 0
    tests = (user_and_socket, unit_bounds, answers, foreign_names, log_secrets, client_address)
    with tempfile.TemporaryDirectory() as folder:
        certificate = str(Path(folder) / "home.crt")
        try:
            run_program(["/usr/bin/openssl", "x509", "-in", "/etc/caddy/home.crt",
                         "-out", certificate], timeout=10, capture_output=True, check=True)
            TLS = ssl.create_default_context(cafile=certificate)
        except Exception as error:
            TLS_ERROR = error
        for test in tests:
            try:
                test()
            except Exception as error:
                failures += 1
                message = " ".join(str(error).splitlines()) or type(error).__name__
                print(f"no {test.__name__} {message}", flush=True)
            else:
                print(f"ok {test.__name__}", flush=True)
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
