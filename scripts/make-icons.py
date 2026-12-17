"""앱 로고 도형(src/icons.rs의 LOGO_*)으로 아이콘 파일(assets/*.ico: 앱 아이콘, 알림 영역 아이콘)을 만든다.

    py scripts/make-icons.py                   (저장소 맨 위에서. Pillow·numpy·scipy가 있어야 한다)
    py scripts/make-icons.py --preview 폴더     (assets는 그대로 두고, 지금 든 아이콘과 새로 그린 것을 늘어놓은 그림만 만든다)

로고는 앱 안의 왼쪽 위 로고와 같은 도형이다 (docs/design-rules.md 5.3): 채운 폴더(LOGO_FOLDER)에서
번개 틈의 가운데 길(LOGO_GAP)을 폭 LOGO_GAP_W로 넓힌 띠(뾰족한 이음, 잘린 끝: gfx.rs app_icon의 Widen과 같다)를 뺀다.
경로 글은 src/icons.rs에서 바로 읽는다: 로고를 고치면 이 스크립트를 다시 돌리면 된다.

.ico는 크기마다 따로 그려서 담는다 (큰 그림을 줄이면 흐려진다). 크기마다
  - 폴더가 틀을 거의 채우게 놓는다 (사방 여백 INSET. 앱 아이콘은 그 여백에 흰 테두리를 두른다)
  - 폴더의 가로·세로 변과 틈의 가로 마디를 화소 경계에 맞춘다 (번지지 않게)
  - 틈은 GAP_MIN_PX 화소보다 좁아지지 않게 한다 (작은 크기에서 뭉개지지 않게)
앱 아이콘은 검은 로고에 흰 테두리를 두르고 틈도 흰색이다 (어두운 작업 표시줄에서도 보이게).
알림 영역 아이콘은 검정·흰색 한 색이고 틈은 비어 있다 (src/tray.rs가 작업 표시줄 밝기로 고른다).
"""
import argparse
import math
import os
import re
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage as ndi

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICONS_RS = os.path.join(ROOT, "src", "icons.rs")
ASSETS = os.path.join(ROOT, "assets")
ICON_SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
TRAY_SIZES = [16, 20, 24, 32, 40, 48]
# 사방 여백 (아이콘 크기에 대한 비율, 적어도 1화소). 앱 아이콘은 이 여백이 흰 테두리다
INSET = 0.03
# 틈의 가장 좁은 폭 (화소). LOGO_GAP_W가 이보다 좁게 그려지는 크기에서만 넓힌다
GAP_MIN_PX = 2.0
# 폴더의 가로 변(탭 위, 몸통 위, 바닥) 사이의 가장 좁은 거리 (화소)
STEP_MIN_PX = 2
# 원호 하나(90도)를 몇 마디로 펼지
ARC_STEPS = 32
# 뾰족한 이음의 한도 (Direct2D 기본값: 이음 길이 ÷ 선 폭의 절반)
MITER_LIMIT = 10.0
FONT = r"C:\Windows\Fonts\malgun.ttf"


def rnd(v):
    """반올림 (0.5는 올림)"""
    return math.floor(v + 0.5)


def read_logo():
    """src/icons.rs의 LOGO_VIEW, LOGO_FOLDER, LOGO_GAP, LOGO_GAP_W"""
    with open(ICONS_RS, encoding="utf-8") as f:
        text = f.read()

    def const(name, pattern):
        m = re.search(rf"pub const {name}: {pattern};", text)
        if not m:
            sys.exit(f"src/icons.rs에서 {name}을 찾지 못했다")
        return m.group(1)

    num, string = r"f32 = ([0-9.]+)", r'&str = "([^"]*)"'
    return {
        "view": float(const("LOGO_VIEW", num)),
        "folder": const("LOGO_FOLDER", string),
        "gap": const("LOGO_GAP", string),
        "gap_w": float(const("LOGO_GAP_W", num)),
    }


TOKEN = re.compile(r"[MmLlHhVvAaZz]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")


def parse_path(d):
    """SVG 경로 글 → 길들 [(점들, 닫혔는지)]과 곧은 마디들 [(a, b)].
    로고 경로가 쓰는 M L H V A Z만 읽는다 (대문자는 절대, 소문자는 상대 좌표. M 뒤에 이어진 좌표는 L)"""
    if re.sub(TOKEN, "", d).strip(" ,\t\r\n"):
        sys.exit(f"경로를 읽지 못했다 (모르는 글자): {d}")
    tokens = TOKEN.findall(d)
    paths, lines = [], []
    pts, cur, start, cmd, i = [], (0.0, 0.0), (0.0, 0.0), None, 0

    def nums(n):
        nonlocal i
        vals = tokens[i : i + n]
        if len(vals) < n or any(v.isalpha() for v in vals):
            sys.exit(f"경로를 읽지 못했다 (숫자 모자람): {d}")
        i += n
        return [float(v) for v in vals]

    while i < len(tokens):
        if tokens[i].isalpha():
            cmd = tokens[i]
            i += 1
            if cmd in "Zz":
                if pts:
                    if pts[-1] != start:
                        lines.append((pts[-1], start))
                    paths.append((pts, True))
                pts, cur = [], start
                continue
        elif cmd is None:
            sys.exit(f"경로를 읽지 못했다 (명령 없이 숫자): {d}")
        rel = cmd.islower()
        ox, oy = cur if rel else (0.0, 0.0)
        c = cmd.upper()
        if c == "M":
            x, y = nums(2)
            if pts:
                paths.append((pts, False))
            cur = start = (ox + x, oy + y)
            pts = [cur]
            cmd = "l" if rel else "L"
            continue
        if not pts:
            pts = [cur]
        if c == "L":
            x, y = nums(2)
            nxt = (ox + x, oy + y)
        elif c == "H":
            nxt = (ox + nums(1)[0], cur[1])
        elif c == "V":
            nxt = (cur[0], oy + nums(1)[0])
        elif c == "A":
            rx, ry, rot, large, sweep, x, y = nums(7)
            nxt = (ox + x, oy + y)
            pts.extend(arc(cur, nxt, rx, ry, rot, large, sweep))
            cur = nxt
            continue
        else:
            sys.exit(f"경로를 읽지 못했다 (읽지 않는 명령 {cmd}): {d}")
        lines.append((cur, nxt))
        pts.append(nxt)
        cur = nxt
    if pts:
        paths.append((pts, False))
    return paths, lines


def arc(p1, p2, rx, ry, rot, large, sweep):
    """끝점으로 적은 타원호 → 점들 (시작점은 빼고 끝점까지). SVG 명세 F.6.5의 중심 구하기"""
    if rx == 0 or ry == 0:
        return [p2]
    phi = math.radians(rot)
    cos, sin = math.cos(phi), math.sin(phi)
    dx, dy = (p1[0] - p2[0]) / 2, (p1[1] - p2[1]) / 2
    x1, y1 = cos * dx + sin * dy, -sin * dx + cos * dy
    rx, ry = abs(rx), abs(ry)
    lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry)
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1
    den = rx * rx * y1 * y1 + ry * ry * x1 * x1
    co = math.sqrt(max(0.0, num / den))
    if bool(large) == bool(sweep):
        co = -co
    cx1, cy1 = co * rx * y1 / ry, -co * ry * x1 / rx
    cx = cos * cx1 - sin * cy1 + (p1[0] + p2[0]) / 2
    cy = sin * cx1 + cos * cy1 + (p1[1] + p2[1]) / 2
    t1 = math.atan2((y1 - cy1) / ry, (x1 - cx1) / rx)
    dt = math.atan2((-y1 - cy1) / ry, (-x1 - cx1) / rx) - t1
    if sweep and dt < 0:
        dt += 2 * math.pi
    elif not sweep and dt > 0:
        dt -= 2 * math.pi
    n = max(2, math.ceil(abs(dt) / (math.pi / 2) * ARC_STEPS))
    out = []
    for k in range(1, n + 1):
        t = t1 + dt * k / n
        x, y = rx * math.cos(t), ry * math.sin(t)
        out.append((cos * x - sin * y + cx, sin * x + cos * y + cy))
    out[-1] = p2
    return out


def widen(pts, w):
    """열린 꺾은선을 폭 w로 넓힌 띠의 윤곽 (뾰족한 이음, 잘린 끝: Direct2D의 기본 선)"""
    p = [np.array(q, float) for q in pts]
    dirs = [(b - a) / np.hypot(*(b - a)) for a, b in zip(p, p[1:])]
    norms = [np.array([-d[1], d[0]]) for d in dirs]
    h = w / 2

    def side(sign):
        out = [p[0] + sign * h * norms[0]]
        for i in range(1, len(p) - 1):
            a, b = dirs[i - 1], dirs[i]
            pa, pb = p[i] + sign * h * norms[i - 1], p[i] + sign * h * norms[i]
            cross = a[0] * b[1] - a[1] * b[0]
            if abs(cross) < 1e-9:
                out.append(pa)
                continue
            t = ((pb - pa)[0] * b[1] - (pb - pa)[1] * b[0]) / cross
            tip = pa + t * a
            if np.hypot(*(tip - p[i])) / h > MITER_LIMIT:
                sys.exit("틈이 너무 뾰족하게 꺾인다: 깎은 이음은 그리지 않는다")
            out.append(tip)
        out.append(p[-1] + sign * h * norms[-1])
        return out

    return [tuple(q) for q in side(1) + side(-1)[::-1]]


def logo_shape(logo):
    """경로 글 → 폴더(다각형들, 둘레, 곧은 변)와 틈(꺾은선)"""
    folder_paths, folder_lines = parse_path(logo["folder"])
    gap_paths, gap_lines = parse_path(logo["gap"])
    if not all(closed for _, closed in folder_paths):
        sys.exit("LOGO_FOLDER가 닫혀 있지 않다")
    if len(gap_paths) != 1 or gap_paths[0][1] or gap_lines != list(zip(gap_paths[0][0], gap_paths[0][0][1:])):
        sys.exit("LOGO_GAP은 꺾은선 하나여야 한다")
    folder = [pts for pts, _ in folder_paths]
    allpts = np.array([q for pts in folder for q in pts])
    return {
        "folder": folder,
        "bounds": (*allpts.min(0), *allpts.max(0)),
        # 화소 경계에 맞출 폴더의 세로 변(x)과 가로 변(y)
        "xs": sorted({a[0] for a, b in folder_lines if a[0] == b[0]}),
        "ys": sorted({a[1] for a, b in folder_lines if a[1] == b[1]}),
        "gap": gap_paths[0][0],
        # 틈의 가로 마디 (y)
        "gap_ys": sorted({a[1] for a, b in gap_lines if a[1] == b[1]}),
    }


def snap_map(pairs, slope):
    """판 좌표 → 화소 좌표. pairs(판 좌표, 맞출 화소 좌표) 사이는 곧게 잇고, 밖은 slope로 늘인다"""
    pairs = sorted(dict(pairs).items())
    src = np.array([s for s, _ in pairs])
    dst = np.maximum.accumulate(np.array([t for _, t in pairs], float))

    def f(v):
        v = np.asarray(v, float)
        out = np.interp(v, src, dst)
        out = np.where(v < src[0], dst[0] + (v - src[0]) * slope, out)
        return np.where(v > src[-1], dst[-1] + (v - src[-1]) * slope, out)

    return f


def place(shape, logo, px, gap_min):
    """px 크기에 놓은 폴더 다각형들과 틈 띠(화소 좌표), 사방 여백(화소)"""
    x0, y0, x1, y1 = shape["bounds"]
    inset = max(1, rnd(px * INSET))
    k = min((px - 2 * inset) / (x1 - x0), (px - 2 * inset) / (y1 - y0))
    w, h = rnd((x1 - x0) * k), rnd((y1 - y0) * k)
    # 남는 한 화소는 위로 (탭 쪽이 가벼워 그쪽 여백이 넓어야 가운데로 보인다)
    left, top = (px - w) // 2, (px - h + 1) // 2
    kx, ky = w / (x1 - x0), h / (y1 - y0)
    g = max(logo["gap_w"], gap_min / k)
    xpairs = [(x0, left), (x1, left + w)] + [(v, rnd(left + (v - x0) * kx)) for v in shape["xs"] if x0 < v < x1]
    ypairs, prev = [(y0, top), (y1, top + h)], top
    for v in shape["ys"]:
        if y0 < v < y1:
            # 폴더의 가로 변끼리는 적어도 STEP_MIN_PX 떨어뜨린다 (작은 크기에서 탭이 한 줄로 얇아지지 않게)
            prev = max(rnd(top + (v - y0) * ky), prev + STEP_MIN_PX)
            ypairs.append((v, prev))
    for c in shape["gap_ys"]:
        # 틈의 가로 마디는 높이를 먼저 정수로 정하고 위 변을 맞춘다 (두 변을 따로 맞추면 얇아질 수 있다)
        tall = max(1, rnd(g * ky))
        t = rnd(top + (c - y0) * ky - tall / 2)
        ypairs += [(c - g / 2, t), (c + g / 2, t + tall)]
    fx, fy = snap_map(xpairs, kx), snap_map(ypairs, ky)

    def move(poly):
        p = np.array(poly, float)
        return list(zip(fx(p[:, 0]), fy(p[:, 1])))

    return [move(p) for p in shape["folder"]], move(widen(shape["gap"], g)), inset


def supersample(px):
    """한 화소를 한 변 몇 칸으로 나눠 볼지 (큰 아이콘은 덜 나눈다)"""
    return max(4, min(16, 1024 // px))


def inside(polys, px, ss):
    """다각형들(화소 좌표) 안에 드는 표본점들 (한 변 px*ss. 감김 수가 0이 아니면 안: 겹친 곳도 안)"""
    n = px * ss
    acc = np.zeros((n, n + 1), np.int32)
    yc = (np.arange(n) + 0.5) / ss
    for poly in polys:
        p = np.asarray(poly, float)
        for (xa, ya), (xb, yb) in zip(p, np.roll(p, -1, axis=0)):
            if ya == yb:
                continue
            rows = np.nonzero((yc >= min(ya, yb)) & (yc < max(ya, yb)))[0]
            if rows.size == 0:
                continue
            x = xa + (yc[rows] - ya) * (xb - xa) / (yb - ya)
            cols = np.clip(np.ceil(x * ss - 0.5), 0, n).astype(int)
            np.add.at(acc, (rows, cols), 1 if yb > ya else -1)
    return np.cumsum(acc, axis=1)[:, :n] != 0


def down(mask, px, ss):
    """표본점들 → 화소마다 덮인 정도 (0..1)"""
    return mask.reshape(px, ss, px, ss).mean(axis=(1, 3))


def app_image(shape, logo, px, gap_min=GAP_MIN_PX):
    """앱 아이콘: 검은 로고에 흰 테두리 (어두운 작업 표시줄에서도 보이게). 틈도 흰색"""
    folder, gap, inset = place(shape, logo, px, gap_min)
    ss = supersample(px)
    solid = inside(folder, px, ss)
    white = ndi.distance_transform_edt(~solid) <= inset * ss
    w, b = down(white, px, ss), down(solid & ~inside([gap], px, ss), px, ss)
    rgb = np.where(w > 0, (w - b) / np.maximum(w, 1e-9), 0) * 255
    out = np.dstack([rgb, rgb, rgb, w * 255])
    return Image.fromarray(np.clip(np.rint(out), 0, 255).astype(np.uint8), "RGBA")


def tray_image(shape, logo, px, color, gap_min=GAP_MIN_PX):
    """알림 영역 아이콘: 한 색, 틈은 비어 있다"""
    folder, gap, _ = place(shape, logo, px, gap_min)
    ss = supersample(px)
    a = down(inside(folder, px, ss) & ~inside([gap], px, ss), px, ss)
    out = Image.new("RGBA", (px, px), color + (0,))
    out.putalpha(Image.fromarray(np.rint(a * 255).astype(np.uint8), "L"))
    return out


def render_all(gap_min=GAP_MIN_PX):
    """파일 이름 → 크기마다 그린 그림들"""
    logo = read_logo()
    shape = logo_shape(logo)
    x0, y0, x1, y1 = shape["bounds"]
    if not (0 <= x0 < x1 <= logo["view"] and 0 <= y0 < y1 <= logo["view"]):
        sys.exit(f"폴더가 판 밖이다: {shape['bounds']}")
    return {
        "sakadu.ico": [app_image(shape, logo, px, gap_min) for px in ICON_SIZES],
        "tray-black.ico": [tray_image(shape, logo, px, (0, 0, 0), gap_min) for px in TRAY_SIZES],
        "tray-white.ico": [tray_image(shape, logo, px, (255, 255, 255), gap_min) for px in TRAY_SIZES],
    }


def read_ico(path):
    """.ico의 그림들 (크기 순)"""
    im = Image.open(path)
    return [im.ico.getimage(s).convert("RGBA") for s in sorted(im.info["sizes"])]


def save_ico(path, images):
    """크기마다 따로 그린 그림을 그대로 담는다. 다시 읽어 화소가 같은지 본다 (Pillow가 큰 그림을 줄여 넣지 않았는지)"""
    images = sorted(images, key=lambda im: -im.size[0])
    images[0].save(path, format="ICO", sizes=[im.size for im in images], append_images=images[1:])
    back = {im.size: im for im in read_ico(path)}
    for im in images:
        if im.size not in back or not np.array_equal(np.asarray(back[im.size]), np.asarray(im)):
            sys.exit(f"{path}: {im.size[0]}px 그림이 그린 것과 다르다")


def font(size):
    try:
        return ImageFont.truetype(FONT, size)
    except OSError:
        return ImageFont.load_default()


# 미리 보기의 바탕: 밝은 작업 표시줄, 어두운 작업 표시줄
LIGHT, DARK = (243, 243, 243, 255), (32, 32, 32, 255)


def sheet(title, rows, sizes):
    """rows: [(이름, 바탕, 그림들)]. 크기마다 1배와 키운 것(가장 가까운 화소)을 늘어놓는다"""
    cell, pad, label_w = 136, 12, 210
    f, fs = font(15), font(12)
    width = label_w + len(sizes) * (cell + pad) + pad
    height = 44 + len(rows) * (cell + 64 + pad)
    out = Image.new("RGBA", (width, height), (255, 255, 255, 255))
    d = ImageDraw.Draw(out)
    d.text((pad, 10), title, fill=(0, 0, 0), font=f)
    y = 44
    for name, bg, images in rows:
        d.text((pad, y + 4), name, fill=(0, 0, 0), font=f)
        by_size = {im.size[0]: im for im in images}
        for j, s in enumerate(sizes):
            x = label_w + j * (cell + pad)
            d.rectangle([x, y, x + cell - 1, y + cell + 52 - 1], fill=bg)
            im = by_size.get(s)
            if im is None:
                continue
            k = cell // s
            big = im.resize((s * k, s * k), Image.NEAREST) if k >= 1 else im.resize((cell, cell), Image.LANCZOS)
            out.alpha_composite(big, (x + (cell - big.size[0]) // 2, y + (cell - big.size[1]) // 2))
            if s <= 64:
                out.alpha_composite(im, (x + (cell - s) // 2, y + cell + (52 - s) // 2))
            tag = f"{s}px" + (f" ×{k}" if k > 1 else " ½" if k < 1 else "")
            d.text((x + 4, y + 2), tag, fill=(128, 128, 128), font=fs)
        y += cell + 64 + pad
    return out


def preview(folder):
    """지금 든 아이콘과 새로 그린 아이콘을 늘어놓은 그림 (assets는 그대로)"""
    os.makedirs(folder, exist_ok=True)
    new = render_all()
    old = {name: read_ico(os.path.join(ASSETS, name)) for name in new}
    sheet(
        "앱 아이콘 (sakadu.ico): 위는 키운 것, 아래 작은 것은 1배",
        [("지금 · 밝게", LIGHT, old["sakadu.ico"]), ("새로 · 밝게", LIGHT, new["sakadu.ico"]),
         ("지금 · 어둡게", DARK, old["sakadu.ico"]), ("새로 · 어둡게", DARK, new["sakadu.ico"])],
        ICON_SIZES,
    ).save(os.path.join(folder, "app.png"))
    sheet(
        "알림 영역 아이콘: 밝은 작업 표시줄에는 검정(tray-black), 어두운 작업 표시줄에는 흰색(tray-white)",
        [("지금 · 검정", LIGHT, old["tray-black.ico"]), ("새로 · 검정", LIGHT, new["tray-black.ico"]),
         ("지금 · 흰색", DARK, old["tray-white.ico"]), ("새로 · 흰색", DARK, new["tray-white.ico"])],
        TRAY_SIZES,
    ).save(os.path.join(folder, "tray.png"))
    print("미리 보기:", folder)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--preview", metavar="폴더", help="assets는 그대로 두고 늘어놓은 그림만 이 폴더에 만든다")
    args = ap.parse_args()
    if args.preview:
        preview(args.preview)
        return
    for name, images in render_all().items():
        save_ico(os.path.join(ASSETS, name), images)
        print(name, "·".join(str(im.size[0]) for im in sorted(images, key=lambda im: im.size[0])))


if __name__ == "__main__":
    sys.exit(main())
