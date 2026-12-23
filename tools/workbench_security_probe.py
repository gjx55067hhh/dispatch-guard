import socket, subprocess, sys, time, os
binary, port = sys.argv[1], int(sys.argv[2])
def raw(req):
    s = socket.create_connection(("127.0.0.1", port), timeout=5)
    s.sendall(req.encode())
    out = b""
    while True:
        c = s.recv(65536)
        if not c: break
        out += c
    s.close()
    return out.decode(errors="replace").split("\r\n", 1)[0] or "<empty>"
def alive(p):
    return p.poll() is None
R = "\r\n"
cases = [
  ("GET / with Host: evil.example", f"GET / HTTP/1.1{R}Host: evil.example{R}{R}", "403"),
  ("GET / with missing Host", f"GET / HTTP/1.1{R}{R}", "403"),
  ("GET / with Host: 127.0.0.1", f"GET / HTTP/1.1{R}Host: 127.0.0.1{R}{R}", "200"),
  ("POST /api/preflight cross-site text/plain", f"POST /api/preflight HTTP/1.1{R}Host: 127.0.0.1{R}Content-Type: text/plain{R}Origin: http://evil.example{R}Content-Length: 2{R}{R}{{}}", "403"),
  ("POST /api/shutdown without X-Dispatch-Guard", f"POST /api/shutdown HTTP/1.1{R}Host: 127.0.0.1{R}Content-Length: 0{R}{R}", "403"),
  ("POST /api/shutdown cross-site text/plain Origin evil.example", f"POST /api/shutdown HTTP/1.1{R}Host: 127.0.0.1{R}Content-Type: text/plain{R}Origin: http://evil.example{R}Content-Length: 1{R}{R}x", "403"),
]
def start():
    q = subprocess.Popen([binary, "serve", "--port", str(port)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    wait_up()
    return q

def wait_up():
    for _ in range(100):
        try:
            socket.create_connection(("127.0.0.1", port), timeout=1).close(); break
        except OSError:
            time.sleep(0.05)

p = start()
fails = 0
for name, req, want in cases:
    if not alive(p):
        print("  (server was stopped by the previous request; restarting it for this case)")
        p = start()
    st = raw(req)
    time.sleep(0.2)
    ok = want in st
    fails += 0 if ok else 1
    print(f"  {name}: {st}; server {'running' if alive(p) else 'STOPPED'} -> {'as expected' if ok else 'UNEXPECTED (expected ' + want + ')'}")
if alive(p):
    st = raw(f"POST /api/shutdown HTTP/1.1{R}Host: 127.0.0.1{R}X-Dispatch-Guard: 1{R}Content-Length: 0{R}{R}")
    try:
        rc = p.wait(timeout=5)
    except subprocess.TimeoutExpired:
        rc = "still running"
    print(f"  POST /api/shutdown with X-Dispatch-Guard: 1: {st}; exit={rc}")
else:
    print(f"  graceful shutdown with header: not attempted, server already stopped (exit={p.returncode})")
print(f"  unexpected results: {fails}")
