#!/usr/bin/env python3
"""Measure wall-clock CLI latency of the release binary vs the Python reference scripts.
Usage: python3 tools/latency.py [reference_src_dir]
Writes evidence/latency.json. Synthetic demo fixtures only."""
import subprocess, time, statistics, json, tempfile, sys, os
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
B = os.path.join(ROOT, 'target/release/dispatch-guard')
# Reference scripts: first CLI argument, else $DISPATCH_GUARD_REF_SRC, else the
# extracted handover pack next to this repository (../handover/extracted/...).
S = sys.argv[1] if len(sys.argv) > 1 else os.environ.get(
    'DISPATCH_GUARD_REF_SRC', os.path.join(os.path.dirname(ROOT), 'handover', 'extracted', 'dispatch-guard', 'src'))
import shutil
d = tempfile.mkdtemp(prefix='dg-lat-')
subprocess.run([B, 'demo', '--dir', d], capture_output=True, check=True)
# The reference dispatch_gate.py imports recipe_gate, absent from the pack: stub it as a no-op.
ref = os.path.join(d, 'ref'); shutil.copytree(S, ref)
open(os.path.join(ref, 'recipe_gate.py'), 'w').write('def check(text):\n    return []\n')
S = ref
# Use ~/ evidence paths with HOME=d so both implementations accept the same book.
for name in ('good-brief.md', 'bad-brief.md'):
    pth = os.path.join(d, name)
    txt = open(pth, encoding='utf-8').read().replace(d + '/', '~/')
    open(pth, 'w', encoding='utf-8').write(txt)
os.environ['HOME'] = d
open(f'{d}/closure.md', 'w').write('- [x] \u7532\n- [x] \u4e59\n')
g = f'{d}/good-brief.md'
def py(script, *a):
    return [sys.executable, os.path.join(S, script), *a]
pairs = {
 'preflight': ([B, 'preflight', g], py('dispatch_preflight.py', g)),
 'gate': ([B, 'gate', g], py('dispatch_gate.py', g)),
 'brief-content': ([B, 'brief-content', g], py('brief_content_gate.py', g)),
 'pack': ([B, 'pack', 'check', g], py('pack_gate.py', g)),
 'pool': ([B, 'pool', 'check', f'{d}/pool-manifest-demo.json'], py('proactive_pool_check.py', f'{d}/pool-manifest-demo.json')),
 'closure': ([B, 'closure', f'{d}/closure.md', '--now', '11:00'], py('closure_ledger_check.py', f'{d}/closure.md', '--now', '11:00')),
}
def bench(c, n=60):
    ts = []; rc = None
    for _ in range(n):
        t = time.perf_counter(); p = subprocess.run(c, capture_output=True, cwd=d); ts.append((time.perf_counter() - t) * 1000); rc = p.returncode
    ts = ts[5:]
    return {'n': len(ts), 'median_ms': round(statistics.median(ts), 2), 'p95_ms': round(sorted(ts)[int(len(ts) * 0.95) - 1], 2), 'exit': rc}
out = {}
for k, (r, p) in pairs.items():
    out[k] = {'rust': bench(r), 'python_reference': bench(p) if os.path.isdir(S) else None}
    print(k, out[k])
req = '\n'.join([
    json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
    json.dumps({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    json.dumps({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "guard_preflight", "arguments": {"path": g}}}),
]) + '\n'
ts = []
for _ in range(40):
    t = time.perf_counter(); p = subprocess.run([B, 'mcp'], input=req, capture_output=True, text=True); ts.append((time.perf_counter() - t) * 1000)
ts = ts[5:]
out['mcp_session_3_requests_rust'] = {'n': len(ts), 'median_ms': round(statistics.median(ts), 2), 'p95_ms': round(sorted(ts)[int(len(ts) * 0.95) - 1], 2)}
print('mcp', out['mcp_session_3_requests_rust'])
out['note'] = 'Wall-clock process time including startup, Linux x86_64, synthetic demo fixtures, 5 warm-up runs discarded. Python reference = handover scripts on CPython ' + sys.version.split()[0] + '. Not field workloads.'
json.dump(out, open(os.path.join(ROOT, 'evidence/latency.json'), 'w'), indent=2, ensure_ascii=False)
