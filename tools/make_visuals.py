#!/usr/bin/env python3
"""Render dark-luxury banner, social preview and charts from measured evidence files."""
import json, re, os
from PIL import Image, ImageDraw, ImageFont, ImageFilter
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
A = os.path.join(ROOT, 'assets'); os.makedirs(A, exist_ok=True)
SERIF = '/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf'
SERIFB = '/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf'
SANS = '/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf'
SANSB = '/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf'
MONO = '/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf'
GOLD = (201, 169, 98); GOLD_L = (232, 208, 150); IVORY = (236, 230, 216); MUTED = (150, 146, 136)
BG0 = (10, 10, 12); BG1 = (24, 22, 20); RED = (176, 74, 66); GREEN = (120, 160, 120)

def font(p, s):
    return ImageFont.truetype(p, s)

def background(w, h):
    img = Image.new('RGB', (w, h), BG0)
    px = img.load()
    for y in range(h):
        for x in range(0, w, 2):
            t = (x / w) * 0.55 + (y / h) * 0.45
            c = tuple(int(BG0[i] + (BG1[i] - BG0[i]) * (1 - t)) for i in range(3))
            px[x, y] = c
            if x + 1 < w: px[x + 1, y] = c
    glow = Image.new('RGB', (w, h), (0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([w * 0.62, -h * 0.5, w * 1.15, h * 0.7], fill=(70, 56, 28))
    glow = glow.filter(ImageFilter.GaussianBlur(w // 12))
    img = Image.blend(img, Image.fromarray(__import__('numpy').maximum(__import__('numpy').asarray(img), __import__('numpy').asarray(glow))), 0.9) if False else Image.composite(glow, img, glow.convert('L').point(lambda v: min(255, v * 3)))
    d = ImageDraw.Draw(img)
    m = int(h * 0.045)
    d.rectangle([m, m, w - m, h - m], outline=(92, 76, 44), width=2)
    d.rectangle([m + 8, m + 8, w - m - 8, h - m - 8], outline=(52, 44, 28), width=1)
    return img

def ratchet(d, cx, cy, r, teeth=18):
    import math
    pts = []
    for i in range(teeth):
        a0 = 2 * math.pi * i / teeth
        a1 = a0 + 2 * math.pi / teeth * 0.55
        a2 = a0 + 2 * math.pi / teeth
        pts += [(cx + r * 0.82 * math.cos(a0), cy + r * 0.82 * math.sin(a0)),
                (cx + r * math.cos(a1), cy + r * math.sin(a1)),
                (cx + r * 0.82 * math.cos(a2), cy + r * 0.82 * math.sin(a2))]
    d.polygon(pts, outline=GOLD, width=3)
    d.ellipse([cx - r * 0.55, cy - r * 0.55, cx + r * 0.55, cy + r * 0.55], outline=GOLD_L, width=3)
    d.ellipse([cx - r * 0.16, cy - r * 0.16, cx + r * 0.16, cy + r * 0.16], fill=GOLD)
    # pawl
    d.line([(cx + r * 1.05, cy - r * 1.25), (cx + r * 0.62, cy - r * 0.78)], fill=GOLD_L, width=6)
    d.polygon([(cx + r * 0.5, cy - r * 0.62), (cx + r * 0.72, cy - r * 0.92), (cx + r * 0.8, cy - r * 0.66)], fill=GOLD_L)

def hero(w, h, path, social=False):
    img = background(w, h); d = ImageDraw.Draw(img)
    s = h / 640
    ratchet(d, int(w * 0.80), int(h * 0.50), int(h * 0.26))
    x = int(w * 0.08)
    d.text((x, int(h * 0.20)), 'DISPATCH DISCIPLINE  ·  MULTI-AGENT ORCHESTRATION', font=font(SANS, int(20 * s)), fill=GOLD)
    d.text((x, int(h * 0.27)), 'DispatchGuard', font=font(SERIFB, int(104 * s)), fill=IVORY)
    d.line([(x, int(h * 0.50)), (x + int(w * 0.36), int(h * 0.50))], fill=GOLD, width=2)
    d.text((x, int(h * 0.53)), 'Hard gates before dispatch, before spawn, after the fact.', font=font(SERIF, int(34 * s)), fill=GOLD_L)
    d.text((x, int(h * 0.63)), 'CLI  ·  PreToolUse hook  ·  MCP stdio server  ·  Agent Ratchet ledger', font=font(SANS, int(22 * s)), fill=MUTED)
    chips = ['preflight', 'gate', 'pack', 'pool', 'spawn', 'closure', 'acceptance']
    cx = x; y = int(h * 0.73)
    f = font(MONO, int(19 * s))
    for c in chips:
        tw = d.textlength(c, font=f)
        d.rounded_rectangle([cx, y, cx + tw + 26 * s, y + 38 * s], radius=6, outline=(110, 90, 50), width=1)
        d.text((cx + 13 * s, y + 8 * s), c, font=f, fill=IVORY)
        cx += tw + 40 * s
    img.save(path, optimize=True)

hero(1600, 640, os.path.join(A, 'banner.png'))
hero(1280, 640, os.path.join(A, 'social-preview.png'), True)

def chart_base(w, h, title, subtitle):
    img = background(w, h); d = ImageDraw.Draw(img)
    d.text((70, 52), title, font=font(SERIFB, 44), fill=IVORY)
    d.text((70, 112), subtitle, font=font(SANS, 22), fill=MUTED)
    d.line([(70, 152), (w - 70, 152)], fill=(92, 76, 44), width=2)
    return img, d

# 1 latency
lat = json.load(open(os.path.join(ROOT, 'evidence/latency.json')))
keys = [k for k in lat if isinstance(lat[k], dict) and 'rust' in lat[k]]
img, d = chart_base(1400, 820, 'CLI latency: DispatchGuard vs Python reference', 'Median wall-clock time · synthetic fixtures · lower is better · pool row marked non-comparable (Python exit 2)')
top, bottom, left, right = 200, 700, 150, 1340
mx = max(lat[k]['python_reference']['median_ms'] for k in keys) * 1.15
def Y(v): return bottom - (bottom - top) * v / mx
for i in range(6):
    v = mx * i / 5; y = Y(v)
    d.line([(left, y), (right, y)], fill=(40, 37, 32), width=1)
    d.text((left - 70, y - 12), f'{v:.0f}', font=font(SANS, 20), fill=MUTED)
d.text((left - 90, top - 34), 'ms', font=font(SANS, 20), fill=MUTED)
gw = (right - left) / len(keys)
for i, k in enumerate(keys):
    cx = left + gw * i + gw / 2
    for j, (who, col) in enumerate((('python_reference', (96, 84, 62)), ('rust', GOLD))):
        v = lat[k][who]['median_ms']; bw = 58
        x0 = cx - bw - 6 + j * (bw + 12)
        if k == 'pool':
            d.rectangle([x0, Y(v), x0 + bw, bottom], outline=col, width=2)
            d.text((x0 + 4, Y(v) - 28), f'{v:.1f}*', font=font(SANSB, 18), fill=MUTED)
        else:
            d.rectangle([x0, Y(v), x0 + bw, bottom], fill=col)
            d.text((x0 + 4, Y(v) - 28), f'{v:.1f}', font=font(SANSB, 20), fill=IVORY if j else MUTED)
    d.text((cx - d.textlength(k, font=font(SANS, 22)) / 2, bottom + 14), k, font=font(SANS, 22), fill=IVORY)
d.rectangle([right - 330, 165, right - 306, 185], fill=GOLD); d.text((right - 298, 162), 'Rust release binary', font=font(SANS, 20), fill=IVORY)
d.rectangle([right - 120, 165, right - 96, 185], fill=(96, 84, 62)); d.text((right - 88, 162), 'Python', font=font(SANS, 20), fill=IVORY)
d.text((70, 770), 'Source: evidence/latency.json · pool bars are outlined only (Python exit 2 — not a like-for-like speed comparison) · gate reference uses a no-op recipe_gate stub', font=font(SANS, 17), fill=MUTED)
img.save(os.path.join(A, 'latency-chart.png'), optimize=True)

# 2 differential
diff = json.load(open(os.path.join(ROOT, 'evidence/differential.json')))['results']
img, d = chart_base(1400, 860, 'Differential parity with the Python reference', 'Random mutations (seed 20261223) · agreement = identical exit code · synthetic inputs, not field data')
y = 200
for k, v in diff.items():
    agree = v['agreement']
    d.text((80, y), k, font=font(MONO, 24), fill=IVORY)
    bx0, bx1 = 420, 1180
    d.rectangle([bx0, y + 4, bx1, y + 30], fill=(38, 35, 30))
    d.rectangle([bx0, y + 4, bx0 + (bx1 - bx0) * agree, y + 30], fill=GOLD if agree == 1 else GOLD_L)
    d.text((1200, y), f"{v['agree']}/{v['cases']}", font=font(SANSB, 24), fill=IVORY)
    y += 72
d.text((70, 800), 'Preflight: 2 disagreements are the documented water-level hardening (Rust reads the report-discipline section; reference matches the gate-record summary).', font=font(SANS, 18), fill=MUTED)
img.save(os.path.join(A, 'differential-chart.png'), optimize=True)

# 3 coverage + tests
cov = open(os.path.join(ROOT, 'evidence/coverage-summary-audit-fix.txt')).read().splitlines()
rows = []
for ln in cov:
    p = ln.split()
    if p and p[0].endswith('.rs'):
        pcts = [float(x[:-1]) for x in p if x.endswith('%')]
        rows.append((p[0], pcts[2]))
tot = [ln for ln in cov if ln.startswith('TOTAL')][0].split()
totpct = [float(x[:-1]) for x in tot if x.endswith("%")][2]
log = open(os.path.join(ROOT, 'evidence/coverage-followup-tests.log')).read()
suites = re.findall(r'test result: ok\. (\d+) passed', log)
img, d = chart_base(1400, 900, 'Line coverage by source file', f'TOTAL line coverage {totpct:.2f}% (cargo-llvm-cov) · {sum(map(int, suites))} tests passed')
y = 190
rows.sort(key=lambda r: r[1])
step = min(36, 640 // max(1, len(rows)))
for name, pct in rows:
    d.text((80, y), name, font=font(MONO, 20), fill=IVORY)
    bx0, bx1 = 380, 1200
    d.rectangle([bx0, y + 3, bx1, y + 24], fill=(38, 35, 30))
    d.rectangle([bx0, y + 3, bx0 + (bx1 - bx0) * pct / 100, y + 24], fill=GOLD if pct >= 80 else RED)
    x80 = bx0 + (bx1 - bx0) * 0.8
    d.line([(x80, y), (x80, y + 28)], fill=(140, 120, 80), width=1)
    d.text((1220, y - 2), f'{pct:.1f}%', font=font(SANSB, 20), fill=IVORY)
    y += step
img.save(os.path.join(A, 'coverage-chart.png'), optimize=True)
print('rows', len(rows), 'total', totpct, 'tests', sum(map(int, suites)))


# 4 workbench preview (static mock of the dark-luxury UI)
img = background(1400, 900); d = ImageDraw.Draw(img)
d.text((70, 48), "DispatchGuard Workbench", font=font(SERIFB, 44), fill=IVORY)
d.text((70, 108), "Local · loopback-only · zero secrets · offline", font=font(SANS, 22), fill=MUTED)
d.line([(70, 150), (1330, 150)], fill=(92, 76, 44), width=2)
panels = [
    (70, 180, 680, 520, "Task-book gates", "preflight · gate · brief-content"),
    (720, 180, 1330, 520, "Ledger & watermark", "inspect · watch once"),
    (70, 540, 680, 860, "Hook blocks & decisions", "guard-blocks.jsonl · gate-decisions.jsonl"),
    (720, 540, 1330, 860, "Pool status", "handover + Agent Ratchet manifests"),
]
for x0,y0,x1,y1,title,sub in panels:
    d.rounded_rectangle([x0,y0,x1,y1], radius=16, outline=GOLD, width=2, fill=(22,20,18))
    d.text((x0+24, y0+22), title, font=font(SERIFB, 28), fill=GOLD_L)
    d.text((x0+24, y0+70), sub, font=font(SANS, 20), fill=MUTED)
    d.rounded_rectangle([x0+24, y0+120, x1-24, y1-24], radius=10, outline=(60,50,30), width=1, fill=(14,13,11))
img.save(os.path.join(A, "workbench-preview.png"), optimize=True)
print("workbench-preview.png")
