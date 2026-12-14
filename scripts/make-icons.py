"""로고 그림 한 장에서 앱 안 로고(src/logo.rs)와 아이콘 파일(assets/*.ico)을 만든다.

    py scripts/make-icons.py            (저장소 맨 위에서. Pillow·numpy·scipy가 있어야 한다)

원본은 assets/logo-source.webp: 번개가 가로지르는 폴더(검은 한 색)와 그 아래 'sakadu' 글자. 그림 부분만 쓴다.
검은 덩어리의 윤곽을 따서 다각형으로 만들고, 두 벌을 낸다:
  - FULL: 원본 그대로 (큰 크기)
  - SMALL: 작은 크기(32px 이하)에서 뭉개지지 않게 흰 틈은 넓히고 가는 번개 꼬리는 굵게 한 것
앱 안의 왼쪽 위 아이콘은 이 다각형을 Direct2D로 바로 그린다 (어느 배율에서도 또렷하다).
.ico는 같은 다각형을 크기마다 따로 그려서 담는다 (큰 그림을 줄이면 흐려진다).
"""
import io
import os
import sys

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage as ndi

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SOURCE = os.path.join(ROOT, "assets", "logo-source.webp")
# 원본에서 그림이 끝나고 글자가 시작하는 높이 (그림 880 위, 글자 886 아래)
TEXT_TOP = 880
# 다각형을 줄이는 오차 (원본 픽셀)
EPS = 1.0
# 이 크기(px)까지는 SMALL을 쓴다 (src/gfx.rs의 LOGO_SMALL_MAX와 같다)
SMALL_MAX = 32
# src/logo.rs의 좌표 눈금: 정사각형 한 변을 이만큼으로 나눈 정수 (원본 그림보다 촘촘하다)
UNITS = 2000
ICON_SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
TRAY_SIZES = [16, 20, 24, 32, 40, 48]


def icon_mask():
    a = np.asarray(Image.open(SOURCE).convert("L"))
    black = a < 128
    lab, _ = ndi.label(black)
    keep = np.zeros_like(black)
    for i, sl in enumerate(ndi.find_objects(lab), 1):
        if sl[0].stop < TEXT_TOP and (lab[sl] == i).sum() > 30:
            keep |= lab == i
    return keep


def erode(mask, r):
    return ndi.distance_transform_edt(mask) > r


def dilate(mask, r):
    return ndi.distance_transform_edt(~mask) <= r


def small_mask(m):
    """흰 틈(번개, 앞뒤 폴더 사이)을 넓히고 가는 꼬리를 굵게"""
    thin = m & ~dilate(erode(m, 13), 13)
    return erode(m, 7) | dilate(thin, 6)


def loops(mask):
    """검은 쪽을 오른쪽에 두고 경계를 따라 도는 닫힌 고리들 (꼭짓점은 픽셀 모서리)"""
    m = np.pad(mask, 1)
    nxt = {}
    ys, xs = np.nonzero(m)
    for y, x in zip(ys, xs):
        if not m[y - 1, x]:
            nxt.setdefault((x, y), []).append((x + 1, y))
        if not m[y, x + 1]:
            nxt.setdefault((x + 1, y), []).append((x + 1, y + 1))
        if not m[y + 1, x]:
            nxt.setdefault((x + 1, y + 1), []).append((x, y + 1))
        if not m[y, x - 1]:
            nxt.setdefault((x, y + 1), []).append((x, y))
    out = []
    while nxt:
        start = next(iter(nxt))
        cur, prev, loop = start, None, []
        while True:
            loop.append(cur)
            c = nxt[cur]
            if len(c) == 1 or prev is None:
                n = c.pop(0)
            else:
                # 대각선으로 만나는 곳에서는 오른쪽으로 꺾는다
                dx, dy = cur[0] - prev[0], cur[1] - prev[1]
                right = (cur[0] - dy, cur[1] + dx)
                n = right if right in c else c[0]
                c.remove(n)
            if not c:
                del nxt[cur]
            prev, cur = cur, n
            if cur == start:
                break
        out.append([(x - 1.0, y - 1.0) for x, y in loop])
    return out


def simplify(pts, eps):
    """Douglas-Peucker (닫힌 고리)"""
    pts = np.array(pts, dtype=float)
    far = int(np.argmax(((pts - pts[0]) ** 2).sum(1)))

    def rec(seg):
        if len(seg) < 3:
            return seg[:1]
        a, b = seg[0], seg[-1]
        d = b - a
        length = np.hypot(*d)
        if length == 0:
            dist = np.hypot(*(seg - a).T)
        else:
            dist = np.abs(d[0] * (seg[:, 1] - a[1]) - d[1] * (seg[:, 0] - a[0])) / length
        k = int(np.argmax(dist))
        if dist[k] <= eps:
            return seg[:1]
        return np.vstack([rec(seg[: k + 1]), rec(seg[k:])])

    r = np.vstack([rec(pts[: far + 1]), rec(np.vstack([pts[far:], pts[:1]]))])
    return [tuple(p) for p in r]


def area(loop):
    p = np.array(loop)
    x, y = p[:, 0], p[:, 1]
    return 0.5 * float((x * np.roll(y, -1) - np.roll(x, -1) * y).sum())


def trace(mask, box):
    """box=(왼쪽, 위, 한 변) 정사각형을 0..1로 본 다각형들. 큰 것부터"""
    l, t, size = box
    polys = [simplify(p, EPS) for p in loops(mask) if abs(area(p)) >= 20]
    polys.sort(key=lambda p: -abs(area(p)))
    return [[((x - l) / size, (y - t) / size) for x, y in p] for p in polys]


def coverage(polys, px, inset=0.0, ss=8):
    """다각형을 px×px에 그린 덮인 정도 (0..255). inset: 사방 여백(px)"""
    s = px * ss
    im = Image.new("L", (s, s), 0)
    d = ImageDraw.Draw(im)
    k = (px - 2 * inset) * ss
    o = inset * ss
    for p in polys:
        d.polygon([(o + x * k, o + y * k) for x, y in p], fill=255 if area(p) > 0 else 0)
    return im.resize((px, px), Image.BOX)


def pick(full, small, px):
    return small if px <= SMALL_MAX else full


def tray_image(polys, px, color):
    out = Image.new("RGBA", (px, px), color + (0,))
    out.putalpha(coverage(polys, px))
    return out


def app_image(polys, px):
    """앱 아이콘: 검은 로고에 흰 테두리 (어두운 작업 표시줄에서도 보이게). 번개와 폴더 사이 틈도 흰색"""
    edge = max(1.0, px * 0.03)
    ss = 8
    cov = np.asarray(coverage(polys, px * ss, inset=edge * ss, ss=1)) > 127
    # 틈을 메운 덩어리를 테두리 두께만큼 넓힌 것이 흰 바탕
    solid = ndi.binary_fill_holes(erode(dilate(cov, px * ss * 0.06), px * ss * 0.06) | cov)
    white = dilate(solid, edge * ss)
    down = lambda m: np.asarray(Image.fromarray((m * 255).astype(np.uint8)).resize((px, px), Image.BOX)).astype(np.float32) / 255
    w, b = down(white), down(cov)
    rgb = np.clip((1 - b) * 255, 0, 255)
    out = np.dstack([rgb, rgb, rgb, np.maximum(w, b) * 255]).astype(np.uint8)
    return Image.fromarray(out, "RGBA")


def save_ico(path, images):
    # 가장 큰 그림을 바탕으로, 크기마다 따로 그린 그림을 그대로 담는다
    images = sorted(images, key=lambda im: -im.size[0])
    images[0].save(path, format="ICO", sizes=[im.size for im in images], append_images=images[1:])


def rust(name, polys, doc):
    lines = [f"/// {doc}", f"pub const {name}: &[&[(u16, u16)]] = &["]
    for p in polys:
        pts = ", ".join(f"({round(x * UNITS)}, {round(y * UNITS)})" for x, y in p)
        lines.append(f"    &[{pts}],")
    lines.append("];")
    return "\n".join(lines)


def main():
    m = icon_mask()
    ys, xs = np.nonzero(m)
    w, h = xs.max() + 1 - xs.min(), ys.max() + 1 - ys.min()
    size = max(w, h) * 1.03
    box = ((xs.min() + xs.max() + 1) / 2 - size / 2, (ys.min() + ys.max() + 1) / 2 - size / 2, size)
    full, small = trace(m, box), trace(small_mask(m), box)

    head = (
        f"//! 앱 로고(번개가 가로지르는 폴더)의 모양: 한 변이 {UNITS}인 정사각형 안의 다각형들. 틈(번개, 앞뒤 폴더 사이)은 비어 있다.\n"
        "//! scripts/make-icons.py가 assets/logo-source.webp에서 만든 파일이다. 손으로 고치지 말고 스크립트를 다시 돌린다.\n"
        "//! 왼쪽 위 앱 아이콘(설정 단추)을 이 모양으로 바로 그린다 (gfx.rs app_icon): 그림을 줄여 쓰지 않아 어느 배율에서도 또렷하다\n\n"
        f"/// 좌표의 눈금: 정사각형의 한 변\npub const UNITS: f32 = {UNITS}.0;\n\n"
        f"/// 이 크기(px)까지는 SMALL을 그린다\npub const SMALL_MAX: f32 = {SMALL_MAX}.0;\n\n"
    )
    body = rust("FULL", full, "원본 그대로 (큰 크기)") + "\n\n" + rust("SMALL", small, "작은 크기용: 흰 틈을 넓히고 가는 번개 꼬리를 굵게 했다") + "\n"
    with io.open(os.path.join(ROOT, "src", "logo.rs"), "w", encoding="utf-8", newline="\r\n") as f:
        f.write(head + body)

    assets = os.path.join(ROOT, "assets")
    save_ico(os.path.join(assets, "sakadu.ico"), [app_image(pick(full, small, px), px) for px in ICON_SIZES])
    save_ico(os.path.join(assets, "tray-black.ico"), [tray_image(pick(full, small, px), px, (0, 0, 0)) for px in TRAY_SIZES])
    save_ico(os.path.join(assets, "tray-white.ico"), [tray_image(pick(full, small, px), px, (255, 255, 255)) for px in TRAY_SIZES])
    print("points:", sum(len(p) for p in full), sum(len(p) for p in small))


if __name__ == "__main__":
    sys.exit(main())
