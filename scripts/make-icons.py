"""앱 왼쪽 위와 같은 SVG 경로(src/icons.rs의 LOGO_PATH)로 Windows 아이콘을 만든다.

    py scripts/make-icons.py                  (저장소 맨 위에서. Pillow와 numpy가 있어야 한다)
    py scripts/make-icons.py --preview 폴더    (assets는 건드리지 않고 바꾸기 전과 뒤를 비교한다)

두 윤곽만 한 색으로 채워 번개와 바깥을 투명하게 둔다. 각 크기의 화소 경계에 맞춰
직접 그린다. 작은 네 크기는 따로 다듬은 경로로 그리고 그 결과를 PNG와 ICO에 같이 쓴다.
"""
import argparse
import math
import os
import re
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICONS_RS = os.path.join(ROOT, "src", "icons.rs")
ASSETS = os.path.join(ROOT, "assets")


# Windows 기본 크기마다 100, 125, 150, 175, 200%의 실제 화소 수. 256은 ICO의 최대 크기.
def scaled_sizes(*bases):
    return sorted({size * step // 4 for size in bases for step in range(4, 9)})


ICON_SIZES = scaled_sizes(16, 24, 32, 48, 64, 128)
TRAY_SIZES = scaled_sizes(16, 24, 32)
INSET = 0.03
ARC_STEPS = 32
FONT = r"C:\Windows\Fonts\malgun.ttf"

# 작은 판은 탭과 번개의 가로 마디를 적어도 두 줄에 걸쳐 놓는다. 직선은 화소 경계에,
# 굽은 모서리와 번개의 꼭짓점은 각 크기의 대각선 기울기와 남는 면적에 맞춰 잡았다.
SMALL_PATHS = {
    16: (
        "M1 4A2 2 0 0 1 3 2H6L8 4H10L5 9H8L3 14A2 2 0 0 1 1 12Z "
        "M13 4A2 2 0 0 1 15 6V12A2 2 0 0 1 13 14H6L13 7H10Z"
    ),
    20: (
        "M1 5.25A2.25 2.25 0 0 1 3.25 3H7L9 5H12L6.5 11H9.5L4 17H3.25A2.25 2.25 0 0 1 1 14.75Z "
        "M15 5H16.75A2.25 2.25 0 0 1 19 7.25V14.75A2.25 2.25 0 0 1 16.75 17H7L14.25 9H11.25Z"
    ),
    24: (
        "M1 5.75A2.75 2.75 0 0 1 3.75 3H9L11 5H15L8 13H11.5L4.5 21H3.75A2.75 2.75 0 0 1 1 18.25Z "
        "M18 5H20.25A2.75 2.75 0 0 1 23 7.75V18.25A2.75 2.75 0 0 1 20.25 21H7.5L16.25 11H12.75Z"
    ),
    32: (
        "M1 7.75A3.75 3.75 0 0 1 4.75 4H11.5L14.5 7H19.5L10 18H14.5L6 28H4.75A3.75 3.75 0 0 1 1 24.25Z "
        "M23.5 7H27.25A3.75 3.75 0 0 1 31 10.75V24.25A3.75 3.75 0 0 1 27.25 28H10L21 15H16.5Z"
    ),
}


def rnd(v):
    """반올림 (0.5는 올림)"""
    return math.floor(v + 0.5)


def read_logo():
    """판 크기와 두 조각으로 된 SVG 경로"""
    with open(ICONS_RS, encoding="utf-8") as f:
        text = f.read()

    def const(name, pattern):
        m = re.search(rf"pub const {name}: {pattern};", text)
        if not m:
            sys.exit(f"src/icons.rs에서 {name}을 찾지 못했다")
        return m.group(1)

    num, string = r"f32 = ([0-9.]+)", r'&str = "([^"]*)"'
    return float(const("LOGO_VIEW", num)), const("LOGO_PATH", string)


def svg(view, path, color):
    """글꼴, 선, 마스크가 없는 단색 SVG"""
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{view:g}" height="{view:g}" viewBox="0 0 {view:g} {view:g}">\n'
        f'  <path fill="{color}" d="{path}"/>\n'
        '</svg>\n'
    )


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


def outlines(path):
    paths, lines = parse_path(path)
    if len(paths) != 2 or not all(closed for _, closed in paths):
        sys.exit("로고는 번개 틈으로 나뉜 두 개의 닫힌 도형이어야 한다")
    return [np.array(pts) for pts, _ in paths], lines


def place(shape, px):
    """작은 크기는 전용 윤곽을, 나머지는 판에 맞춘 공통 도형을 쓴다."""
    if px in SMALL_PATHS:
        return outlines(SMALL_PATHS[px])[0]
    polys, lines = shape
    points = np.vstack(polys)
    x0, y0 = points.min(0)
    x1, y1 = points.max(0)
    inset = max(1, rnd(px * INSET))
    k = (px - 2 * inset) / max(x1 - x0, y1 - y0)
    w, h = rnd((x1 - x0) * k), rnd((y1 - y0) * k)
    left, top = (px - w) // 2, (px - h + 1) // 2

    # 폴더와 번개의 가로 변은 두 끝을 같은 화소 경계로 옮긴다. 변 사이는 비례로 늘인다.
    ys = sorted({y0, y1} | {a[1] for a, b in lines if a[1] == b[1]})
    rows = [top + rnd((y - y0) * h / (y1 - y0)) for y in ys]
    return [
        np.column_stack((left + (p[:, 0] - x0) * w / (x1 - x0), np.interp(p[:, 1], ys, rows)))
        for p in polys
    ]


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


def render_all():
    """크기마다 한 번만 그린 알파를 두 색과 모든 파일에 함께 쓴다."""
    view, path = read_logo()
    shape = outlines(path)
    pts = np.vstack(shape[0])
    if pts.min() < 0 or pts.max() > view:
        sys.exit("로고가 판 밖이다")

    black, white = {}, {}
    for px in sorted(set(ICON_SIZES) | set(TRAY_SIZES) | SMALL_PATHS.keys()):
        ss = supersample(px)
        coverage = down(inside(place(shape, px), px, ss), px, ss)
        # 28px 이하에서는 대각선에 아주 옅게 남는 화소가 번개 양쪽을 잇는다.
        # 양 끝의 9%만 완전히 비우거나 채우고 그 사이는 부드럽게 유지한다.
        if px <= 28:
            coverage = np.clip((coverage - 0.09) / 0.82, 0, 1)
        alpha = Image.fromarray(np.rint(coverage * 255).astype(np.uint8))
        for images, color in ((black, "black"), (white, "white")):
            image = Image.new("RGBA", (px, px), color)
            image.putalpha(alpha)
            images[px] = image

    icons = {
        "sakadu.ico": [black[px] for px in ICON_SIZES],
        "sakadu-dark.ico": [white[px] for px in ICON_SIZES],
        "tray-black.ico": [black[px] for px in TRAY_SIZES],
        "tray-white.ico": [white[px] for px in TRAY_SIZES],
    }
    vectors = {"sakadu.svg": svg(view, path, "#000000"), "sakadu-dark.svg": svg(view, path, "#ffffff")}
    small = {
        f"sakadu{suffix}-{px}.png": images[px]
        for suffix, images in (("", black), ("-dark", white))
        for px in SMALL_PATHS
    }
    return icons, vectors, small


def read_ico(path):
    """.ico의 그림들 (크기 순)"""
    with Image.open(path) as im:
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
    for name in (FONT, "NotoSansCJK-Regular.ttc"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


# 미리 보기의 바탕: 밝은 작업 표시줄, 어두운 작업 표시줄
LIGHT, DARK = (243, 243, 243, 255), (32, 32, 32, 255)


def sheet(title, rows, sizes):
    """rows: [(이름, 바탕, 그림들)]. 크기마다 1배와 키운 것(가장 가까운 화소)을 늘어놓는다"""
    cell, pad, label_w = 136, 12, 148
    f, fs = font(15), font(12)
    width = label_w + len(sizes) * (cell + pad) + pad
    height = 44 + len(rows) * (cell + 76 + pad)
    out = Image.new("RGBA", (width, height), (255, 255, 255, 255))
    d = ImageDraw.Draw(out)
    d.text((pad, 10), title, fill=(0, 0, 0), font=f)
    y = 44
    for name, bg, images in rows:
        d.text((pad, y + 4), name, fill=(0, 0, 0), font=f)
        by_size = {im.size[0]: im for im in images}
        for j, s in enumerate(sizes):
            x = label_w + j * (cell + pad)
            d.rectangle([x, y, x + cell - 1, y + cell + 64 - 1], fill=bg)
            im = by_size.get(s)
            if im is None:
                continue
            k = cell // s
            big = im.resize((s * k, s * k), Image.NEAREST) if k >= 1 else im.resize((cell, cell), Image.LANCZOS)
            out.alpha_composite(big, (x + (cell - big.size[0]) // 2, y + (cell - big.size[1]) // 2))
            if s <= 64:
                out.alpha_composite(im, (x + (cell - s) // 2, y + cell + (64 - s) // 2))
            tag = f"{s}px" + (f" ×{k}" if k > 1 else " 축소" if k < 1 else "")
            d.text((x + 4, y + 2), tag, fill=(128, 128, 128), font=fs)
        y += cell + 76 + pad
    return out


def preview(folder):
    """지금 든 아이콘과 새로 그린 아이콘을 늘어놓은 그림 (assets는 그대로)"""
    os.makedirs(folder, exist_ok=True)
    new, _, _ = render_all()
    old = {name: read_ico(os.path.join(ASSETS, name)) for name in new if os.path.exists(os.path.join(ASSETS, name))}
    sheet(
        "앱 아이콘 (sakadu.ico): 위는 키운 것, 아래 작은 것은 1배",
        [("지금 · 밝게", LIGHT, old["sakadu.ico"]), ("새로 · 밝게", LIGHT, new["sakadu.ico"]),
         ("지금 · 어둡게", DARK, old.get("sakadu-dark.ico", old["sakadu.ico"])), ("새로 · 어둡게", DARK, new["sakadu-dark.ico"])],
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
    icons, vectors, small = render_all()
    for name, data in vectors.items():
        with open(os.path.join(ASSETS, name), "w", encoding="utf-8", newline="\n") as f:
            f.write(data)
    for name, image in small.items():
        image.save(os.path.join(ASSETS, name))
    for name, images in icons.items():
        save_ico(os.path.join(ASSETS, name), images)
        print(name, "·".join(str(im.size[0]) for im in sorted(images, key=lambda im: im.size[0])))


if __name__ == "__main__":
    sys.exit(main())
