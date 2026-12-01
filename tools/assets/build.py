"""Turn the CC0 sources in tools/assets/.cache into the game's assets.

Writes web/assets/ (textures, models.bin, sounds) and src/assets_gen.rs.
Run tools/assets/fetch.py first. Needs numpy, scipy, pillow and fast-simplification.

Trees: trunk and branch meshes come from Poly Haven's fir_tree_01 and pine_tree_01
(simplified). Their needles are real geometry, millions of triangles; they are
resampled into cards that use the twig sprites of the same model's own atlas, so the
crown keeps the density and shape of the scanned tree.
"""

import json
import math
import zlib
import os
import struct
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter
from scipy import ndimage
from scipy.spatial import cKDTree

import fast_simplification

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
CACHE = os.path.join(HERE, ".cache")
OUT = os.path.join(ROOT, "web", "assets")
GEN = os.path.join(ROOT, "src", "assets_gen.rs")
RNG = np.random.default_rng(7)

GROUND_SIZE = 1024
BARK_SIZE = 512
LEAF_SIZE = 1024

CT = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
NC = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}

# Vertex classes, read by the plant shader.
OPAQUE = 0
FOLIAGE = 1
MOSSY = 2


def ph(*p):
    return os.path.join(CACHE, "ph", *p)


def acg(*p):
    return os.path.join(CACHE, "acg", *p)


# ---------------------------------------------------------------- glTF


class Gltf:
    def __init__(self, name):
        base = ph(name)
        self.base = base
        self.g = json.load(open(os.path.join(base, f"{name}.gltf")))
        uri = self.g["buffers"][0]["uri"]
        self.bin = np.memmap(os.path.join(base, uri), dtype=np.uint8, mode="r")

    def acc(self, i):
        a = self.g["accessors"][i]
        bv = self.g["bufferViews"][a["bufferView"]]
        off = bv.get("byteOffset", 0) + a.get("byteOffset", 0)
        n = NC[a["type"]]
        dt = np.dtype(CT[a["componentType"]])
        cnt = a["count"]
        stride = bv.get("byteStride", 0)
        if stride and stride != n * dt.itemsize:
            raw = np.lib.stride_tricks.as_strided(self.bin[off:], shape=(cnt, n * dt.itemsize), strides=(stride, 1))
            arr = np.ascontiguousarray(raw).view(dt).reshape(cnt, n)
        else:
            arr = np.frombuffer(self.bin, dtype=dt, count=cnt * n, offset=off).reshape(cnt, n)
        if a.get("normalized") and dt.kind in "iu":
            arr = arr.astype(np.float32) / float(np.iinfo(dt).max)
        return arr if n > 1 else arr[:, 0]

    def node_mesh(self, node_name):
        for n in self.g["nodes"]:
            if n.get("name") == node_name:
                return n
        raise KeyError(node_name)

    def nodes(self):
        return [n for n in self.g["nodes"] if "mesh" in n]

    def material_image(self, mi, which="base"):
        m = self.g["materials"][mi]
        if which == "base":
            ref = m["pbrMetallicRoughness"]["baseColorTexture"]
        else:
            ref = m["normalTexture"]
        tex = self.g["textures"][ref["index"]]
        uri = self.g["images"][tex["source"]]["uri"]
        tr = ref.get("extensions", {}).get("KHR_texture_transform", {})
        return os.path.join(self.base, uri), tr

    def prims(self, node):
        """Primitives of a node, in node-local space with the node's rotation and scale applied."""
        mesh = self.g["meshes"][node["mesh"]]
        out = []
        rot = node.get("rotation")
        scale = np.array(node.get("scale", [1, 1, 1]), dtype=np.float64)
        R = quat_mat(rot) if rot else np.eye(3)
        for p in mesh["primitives"]:
            at = p["attributes"]
            pos = self.acc(at["POSITION"]).astype(np.float64) * scale @ R.T
            nrm = self.acc(at["NORMAL"]).astype(np.float64) @ R.T if "NORMAL" in at else None
            uv = self.acc(at["TEXCOORD_0"]).astype(np.float64) if "TEXCOORD_0" in at else np.zeros((len(pos), 2))
            idx = self.acc(p["indices"]).astype(np.int64).reshape(-1, 3)
            mi = p.get("material", 0)
            _, tr = self.material_image(mi)
            if tr:
                s = np.array(tr.get("scale", [1, 1]))
                o = np.array(tr.get("offset", [0, 0]))
                uv = uv * s + o
            out.append(dict(pos=pos, nrm=nrm, uv=uv, idx=idx, mat=mi, name=self.g["materials"][mi]["name"]))
        return out


def quat_mat(q):
    x, y, z, w = q
    return np.array(
        [
            [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
        ]
    )


# ---------------------------------------------------------------- textures


def load_rgb(path, size):
    return Image.open(path).convert("RGB").resize((size, size), Image.LANCZOS)


def load_gray(path, size):
    return Image.open(path).convert("L").resize((size, size), Image.LANCZOS)


def save_webp(img, rel, quality=82, lossless=False):
    path = os.path.join(OUT, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path, "WEBP", quality=quality, method=6, lossless=lossless, exact=True)
    return rel


def dilate_rgb(rgb, alpha, thresh=0.35):
    """Bleed opaque colours into transparent texels so mipmaps do not darken the cut edges."""
    a = np.asarray(alpha, dtype=np.float32) / 255.0
    c = np.asarray(rgb, dtype=np.float32)
    mask = a < thresh
    if mask.all():
        return rgb
    _, (iy, ix) = ndimage.distance_transform_edt(mask, return_indices=True)
    filled = c[iy, ix]
    out = np.where(mask[..., None], filled, c)
    soft = ndimage.uniform_filter(out, size=(9, 9, 1))
    out = np.where(mask[..., None], soft, out)
    return Image.fromarray(np.clip(out, 0, 255).astype(np.uint8))


def flat_normal(size):
    return Image.new("RGB", (size, size), (128, 128, 255))


def normal_from_height(gray, strength=2.0):
    h = np.asarray(gray, dtype=np.float32) / 255.0
    dx = np.roll(h, -1, 1) - np.roll(h, 1, 1)
    dy = np.roll(h, -1, 0) - np.roll(h, 1, 0)
    n = np.stack([-dx * strength, dy * strength, np.ones_like(h)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return Image.fromarray(((n * 0.5 + 0.5) * 255).astype(np.uint8))


class Layers:
    def __init__(self, folder, size):
        self.folder = folder
        self.size = size
        self.names = []
        self.files = []

    def add(self, name, color, normal, alpha=None, quality=80):
        if name in self.names:
            return self.names.index(name)
        s = self.size
        color = color.resize((s, s), Image.LANCZOS)
        normal = normal.convert("RGB").resize((s, s), Image.LANCZOS)
        if alpha is not None:
            alpha = alpha.resize((s, s), Image.LANCZOS)
            color = dilate_rgb(color, alpha)
            normal = dilate_rgb(normal, alpha)
            rgba = color.copy()
            rgba.putalpha(alpha)
            c = save_webp(rgba, f"{self.folder}/{name}_c.webp", quality)
        else:
            c = save_webp(color.convert("RGB"), f"{self.folder}/{name}_c.webp", quality)
        n = save_webp(normal, f"{self.folder}/{name}_n.webp", 78)
        self.names.append(name)
        self.files.append((c, n))
        return len(self.names) - 1


GROUND = Layers("ground", GROUND_SIZE)
BARK = Layers("bark", BARK_SIZE)
LEAF = Layers("leaf", LEAF_SIZE)

# Order matters: the terrain shader refers to these indices.
GROUND_LAYERS = [
    ("needles", "forest_leaves_04"),
    ("moss", "acg:Moss002"),
    ("litter", "forrest_ground_01"),
    ("rock", "mossy_rock"),
    ("path", "rocky_trail"),
    ("asphalt", "asphalt_02"),
    ("gravel", "rocks_ground_01"),
    ("grass", "leafy_grass"),
    ("soil", "forest_ground_04"),
]


def build_ground():
    for name, src in GROUND_LAYERS:
        s = GROUND_SIZE
        if src.startswith("acg:"):
            a = src[4:]
            base = acg(a, f"{a}_1K-JPG")
            color = load_rgb(base + "_Color.jpg", s)
            normal = load_rgb(base + "_NormalGL.jpg", s)
            height = load_gray(base + "_Displacement.jpg", s)
        else:
            color = load_rgb(ph(src, f"{src}_diff_1k.jpg"), s)
            normal = load_rgb(ph(src, f"{src}_nor_1k.jpg"), s)
            hp = ph(src, f"{src}_disp_1k.jpg")
            height = load_gray(hp, s) if os.path.exists(hp) else color.convert("L")
        # Height replaces the normal's z (rebuilt in the shader) so both maps stay lossy RGB.
        h = np.asarray(height, dtype=np.float32)
        h = (h - h.min()) / max(h.max() - h.min(), 1.0) * 255.0
        nrm = np.asarray(normal).copy()
        nrm[..., 2] = h.astype(np.uint8)
        c = save_webp(color, f"ground/{name}_c.webp", 78)
        n = save_webp(Image.fromarray(nrm), f"ground/{name}_n.webp", 80)
        GROUND.names.append(name)
        GROUND.files.append((c, n))


BARK_SRC = {}


def bark_layer(name, path_c, path_n, transform=None):
    key = (path_c, path_n)
    if key in BARK_SRC:
        return BARK_SRC[key]
    color = Image.open(path_c).convert("RGB")
    normal = Image.open(path_n).convert("RGB")
    BARK_SRC[key] = BARK.add(name, color, normal)
    return BARK_SRC[key]


def leaf_layer(name, path_c, path_a, path_n):
    color = Image.open(path_c).convert("RGB")
    alpha = Image.open(path_a).convert("L")
    normal = Image.open(path_n).convert("RGB") if path_n else flat_normal(LEAF_SIZE)
    return LEAF.add(name, color, normal, alpha)


def sprite_rects(alpha_path, region=(0.0, 0.0, 1.0, 1.0), min_area=0.002):
    """Find the twig sprites in an atlas. Returns (base_uv, tip_uv, half_width_uv) in glTF uv space."""
    a = np.asarray(Image.open(alpha_path).convert("L").resize((512, 512)), dtype=np.float32) / 255.0
    x0, y0, x1, y1 = [int(v * 512) for v in region]
    mask = np.zeros_like(a, dtype=bool)
    mask[y0:y1, x0:x1] = a[y0:y1, x0:x1] > 0.4
    mask = ndimage.binary_closing(mask, iterations=3)
    lab, n = ndimage.label(mask)
    out = []
    for i in range(1, n + 1):
        ys, xs = np.nonzero(lab == i)
        if len(xs) < min_area * 512 * 512:
            continue
        pts = np.stack([xs, ys], 1).astype(np.float64)
        c = pts.mean(0)
        cov = np.cov((pts - c).T)
        w, v = np.linalg.eigh(cov)
        axis = v[:, 1]
        if axis[1] > 0:
            axis = -axis  # point the axis up the image, base at the bottom
        perp = np.array([-axis[1], axis[0]])
        t = (pts - c) @ axis
        s = (pts - c) @ perp
        base = c + axis * t.min()
        tip = c + axis * t.max()
        mid = (base + tip) * 0.5 + perp * (s.max() + s.min()) * 0.5
        half_w = (s.max() - s.min()) * 0.5
        span = tip - base
        base = mid - span * 0.5
        tip = mid + span * 0.5
        out.append((base / 512.0, tip / 512.0, half_w / 512.0, len(xs)))
    out.sort(key=lambda r: -r[3])
    return out


# ---------------------------------------------------------------- meshes


class Mesh:
    def __init__(self):
        self.pos = []
        self.nrm = []
        self.uv = []
        self.ao = []
        self.layer = []
        self.cls = []
        self.wind = []
        self.idx = []
        self.n = 0

    def add(self, pos, nrm, uv, idx, layer, cls, ao=None, wind=None):
        k = len(pos)
        self.pos.append(np.asarray(pos, np.float32))
        nn = np.asarray(nrm, np.float32)
        nn = nn / np.maximum(np.linalg.norm(nn, axis=1, keepdims=True), 1e-6)
        self.nrm.append(nn)
        self.uv.append(np.asarray(uv, np.float32))
        self.ao.append(np.ones(k, np.float32) if ao is None else np.asarray(ao, np.float32))
        self.wind.append(np.zeros(k, np.float32) if wind is None else np.asarray(wind, np.float32))
        self.layer.append(np.full(k, layer, np.uint8))
        self.cls.append(np.full(k, cls, np.uint8))
        self.idx.append(np.asarray(idx, np.int64).reshape(-1) + self.n)
        self.n += k

    def tris(self):
        return sum(len(i) for i in self.idx) // 3

    def pack(self):
        pos = np.concatenate(self.pos)
        nrm = np.concatenate(self.nrm)
        uv = np.concatenate(self.uv)
        ao = np.clip(np.concatenate(self.ao), 0, 1)
        wind = np.clip(np.concatenate(self.wind), 0, 1)
        layer = np.concatenate(self.layer)
        cls = np.concatenate(self.cls)
        idx = np.concatenate(self.idx)
        assert len(pos) < 65536, len(pos)
        n = len(pos)
        rec = np.zeros(n, dtype=[("p", "<f4", 3), ("n", "i1", 4), ("uv", "<f2", 2), ("x", "u1", 4)])
        rec["p"] = pos
        rec["n"][:, :3] = np.clip(np.round(nrm * 127), -127, 127)
        rec["n"][:, 3] = np.round(ao * 127)
        rec["uv"] = uv
        rec["x"][:, 0] = layer
        rec["x"][:, 1] = cls
        rec["x"][:, 2] = np.round(wind * 255)
        rec["x"][:, 3] = RNG.integers(0, 256, n)
        return rec.tobytes(), idx.astype("<u2").tobytes(), n, len(idx), pos


def smooth_normals(pos, idx):
    tri = pos[idx]
    fn = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    vn = np.zeros_like(pos)
    for k in range(3):
        np.add.at(vn, idx[:, k], fn)
    return vn / np.maximum(np.linalg.norm(vn, axis=1, keepdims=True), 1e-9)


def simplify(prim, target, reproject=True):
    """Simplify positions, then rebuild per-corner uvs from the nearest original triangle."""
    pos, idx, uv, nrm = prim["pos"], prim["idx"], prim["uv"], prim["nrm"]
    if len(idx) > target:
        weld_key = np.round(pos / 1e-4).astype(np.int64)
        _, inv, = np.unique(weld_key, axis=0, return_inverse=True)[0:2]
        inv = inv.reshape(-1)
        wpos = np.zeros((inv.max() + 1, 3))
        wpos[inv] = pos
        widx = inv[idx]
        good = (widx[:, 0] != widx[:, 1]) & (widx[:, 1] != widx[:, 2]) & (widx[:, 0] != widx[:, 2])
        widx = widx[good]
        npos, nidx = fast_simplification.simplify(wpos, widx.astype(np.int32), target_count=int(target), agg=6)
    else:
        npos, nidx = pos, idx
        if not reproject:
            return pos, nrm if nrm is not None else smooth_normals(pos, idx), uv, idx
    # Corner uvs by barycentric projection onto the nearest source triangle.
    src = pos[idx]
    cent = src.mean(1)
    tree = cKDTree(cent)
    corners = npos[nidx].reshape(-1, 3)
    tcent = npos[nidx].mean(1)
    _, near = tree.query(tcent)
    near = np.repeat(near, 3)
    a, b, c = src[near, 0], src[near, 1], src[near, 2]
    v0, v1, v2 = b - a, c - a, corners - a
    d00 = (v0 * v0).sum(1)
    d01 = (v0 * v1).sum(1)
    d11 = (v1 * v1).sum(1)
    d20 = (v2 * v0).sum(1)
    d21 = (v2 * v1).sum(1)
    den = d00 * d11 - d01 * d01
    den = np.where(np.abs(den) < 1e-14, 1e-14, den)
    w1 = (d11 * d20 - d01 * d21) / den
    w2 = (d00 * d21 - d01 * d20) / den
    w1 = np.clip(w1, -0.5, 1.5)
    w2 = np.clip(w2, -0.5, 1.5)
    w0 = 1 - w1 - w2
    tuv = uv[idx[near]]
    cuv = tuv[:, 0] * w0[:, None] + tuv[:, 1] * w1[:, None] + tuv[:, 2] * w2[:, None]
    sn = smooth_normals(npos, nidx)
    cn = sn[nidx].reshape(-1, 3)
    # Weld identical corners back together.
    key = np.concatenate([np.round(corners / 1e-4), np.round(cuv / 1e-4)], 1).astype(np.int64)
    _, first, inv = np.unique(key, axis=0, return_index=True, return_inverse=True)
    inv = inv.reshape(-1)
    return corners[first], cn[first], cuv[first], inv.reshape(-1, 3)


def bounds(pos):
    return pos.min(0), pos.max(0)


def twig_cards(mesh, twig, sprites, layer, voxel, trunk_xz, crown, seed, density=1.0, min_frac=0.15):
    """Resample needle geometry into sprig cards. Returns the number of cards."""
    rng = np.random.default_rng(seed)
    pos, idx = twig["pos"], twig["idx"]
    tri = pos[idx]
    cent = tri.mean(1)
    area = np.linalg.norm(np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]), axis=1) * 0.5
    jitter = rng.random(3) * voxel
    key = np.floor((cent + jitter) / voxel).astype(np.int64)
    _, vid = np.unique(key, axis=0, return_inverse=True)
    vid = vid.reshape(-1)
    nv = vid.max() + 1
    w = np.bincount(vid, area, nv)
    keep = w > np.percentile(w, 100 * min_frac) if nv > 10 else w > 0
    m = np.stack([np.bincount(vid, area * cent[:, k], nv) for k in range(3)], 1) / w[:, None]
    d = cent - m[vid]
    cov = np.zeros((nv, 3, 3))
    for i in range(3):
        for j in range(i, 3):
            cov[:, i, j] = cov[:, j, i] = np.bincount(vid, area * d[:, i] * d[:, j], nv) / w
    lam, vec = np.linalg.eigh(cov + np.eye(3) * 1e-8)
    e1 = vec[:, :, 2]
    e3 = vec[:, :, 0]
    radial = m.copy()
    radial[:, 0] -= trunk_xz[0]
    radial[:, 2] -= trunk_xz[1]
    radial[:, 1] = 0
    rl = np.linalg.norm(radial, axis=1, keepdims=True)
    radial = radial / np.maximum(rl, 1e-6)
    # Sprigs point away from the trunk and droop a little.
    flip = (e1 * radial).sum(1) < 0
    e1[flip] *= -1
    e1[:, 1] = np.clip(e1[:, 1], -0.55, 0.35)
    e1 /= np.linalg.norm(e1, axis=1, keepdims=True)
    e3 = e3 - e1 * (e3 * e1).sum(1, keepdims=True)
    e3 /= np.maximum(np.linalg.norm(e3, axis=1, keepdims=True), 1e-6)
    e3[e3[:, 1] < 0] *= -1
    e2 = np.cross(e3, e1)
    ids = np.nonzero(keep)[0]
    if density < 1.0:
        ids = ids[rng.random(len(ids)) < density]
    ymin, ymax, rprof = crown
    P, N, UV, I, AO, WI = [], [], [], [], [], []
    base_i = 0
    for v in ids:
        hl = np.clip(2.4 * math.sqrt(max(lam[v, 2], 0)), 0.45 * voxel, 1.25 * voxel)
        hw = np.clip(2.4 * math.sqrt(max(lam[v, 1], 0)), 0.35 * voxel, 0.95 * voxel)
        hl *= 1.0 + 0.25 * rng.random()
        spr = sprites[rng.integers(0, len(sprites))]
        sb, st, sw = np.array(spr[0]), np.array(spr[1]), spr[2]
        span = np.linalg.norm(st - sb)
        aspect = (2 * sw) / max(span, 1e-6)
        hw = max(hw, hl * aspect * 0.85)
        roll = (rng.random() - 0.5) * 0.9
        a1 = e1[v]
        a2 = e2[v] * math.cos(roll) + e3[v] * math.sin(roll)
        nn = np.cross(a1, a2)
        if nn[1] < 0:
            nn = -nn
        c = m[v] + a1 * hl * 0.15
        base = c - a1 * hl
        tip = c + a1 * hl
        quad = np.array([base - a2 * hw, base + a2 * hw, tip + a2 * hw, tip - a2 * hw])
        sdir = (st - sb) / max(span, 1e-6)
        sperp = np.array([-sdir[1], sdir[0]])
        quv = np.array([sb - sperp * sw, sb + sperp * sw, st + sperp * sw, st - sperp * sw])
        quv[:, 1] = quv[:, 1]
        # Lighting normal: blend card normal with the crown's outward direction.
        out = m[v] - np.array([trunk_xz[0], m[v][1] - 0.6, trunk_xz[1]])
        out /= max(np.linalg.norm(out), 1e-6)
        ln = nn * 0.35 + out * 0.65
        ln /= np.linalg.norm(ln)
        h = (m[v][1] - ymin) / max(ymax - ymin, 1e-3)
        rmax = np.interp(m[v][1], rprof[0], rprof[1])
        rr = float(rl[v, 0]) / max(rmax, 0.2)
        ao = np.clip(0.28 + 0.62 * rr ** 0.9 * (0.55 + 0.45 * h) + 0.12 * h, 0.2, 1.0)
        windw = np.clip(0.25 + 0.75 * rr, 0, 1) * (0.3 + 0.7 * h)
        P.append(quad)
        N.append(np.repeat(ln[None], 4, 0))
        UV.append(quv)
        AO.append(np.full(4, ao))
        WI.append(np.array([windw * 0.6, windw * 0.6, windw, windw]))
        I.append(np.array([0, 1, 2, 0, 2, 3]) + base_i)
        base_i += 4
    if not P:
        return 0
    mesh.add(np.concatenate(P), np.concatenate(N), np.concatenate(UV), np.concatenate(I), layer, FOLIAGE,
             np.concatenate(AO), np.concatenate(WI))
    return len(ids)


def crown_profile(pos, trunk_xz):
    r = np.hypot(pos[:, 0] - trunk_xz[0], pos[:, 2] - trunk_xz[1])
    y = pos[:, 1]
    bins = np.linspace(y.min(), y.max(), 24)
    idx = np.clip(np.digitize(y, bins) - 1, 0, len(bins) - 2)
    rp = np.zeros(len(bins) - 1)
    for b in range(len(bins) - 1):
        sel = r[idx == b]
        rp[b] = np.percentile(sel, 95) if len(sel) else 0.3
    centers = (bins[:-1] + bins[1:]) * 0.5
    return y.min(), y.max(), (centers, np.maximum(rp, 0.3))


def wood_part(mesh, prim, target, layer, ymax, cls=OPAQUE, base_ao=0.55, wind_scale=0.15):
    p, n, uv, idx = simplify(prim, target)
    h = np.clip(p[:, 1] / max(ymax, 1e-3), 0, 1)
    ao = base_ao + (1 - base_ao) * np.clip(h * 1.6, 0, 1)
    mesh.add(p, n, uv, idx, layer, cls, ao, h * wind_scale)


# ---------------------------------------------------------------- models

MODELS = []  # (name, kind, lods[Mesh], meta)


def add_model(name, kind, lods, **meta):
    MODELS.append((name, kind, lods, meta))
    print(f"  {name}: " + ", ".join(f"{m.tris()} tris" for m in lods), flush=True)


def conifer(src, sprites_region, prefix, kind):
    g = Gltf(src)
    twig_c, twig_a, twig_n = None, None, None
    layers = {}
    nodes = g.nodes()
    for mi, m in enumerate(g.g["materials"]):
        path_c, _ = g.material_image(mi)
        path_n, _ = g.material_image(mi, "normal")
        nm = m["name"].replace(src + "_", "")
        if nm == "twig":
            alpha = os.path.join(g.base, "textures", f"{src}_twig_alpha_1k.png")
            if not os.path.exists(alpha):
                alpha = os.path.join(g.base, "textures", f"{src}_twig_alpha_1k.jpg")
            layers[mi] = leaf_layer(f"{prefix}_twig", path_c, alpha, path_n)
            twig_a = alpha
        else:
            layers[mi] = bark_layer(f"{prefix}_{nm}", path_c, path_n)
    sprites = sprite_rects(twig_a, sprites_region)
    print(f"  {prefix}: {len(sprites)} twig sprites", flush=True)
    sprites = sprites[: max(3, len(sprites))]
    for node in nodes:
        var = node["name"].split("_")[3] if src.startswith(("fir", "pine")) else "a"
        prims = g.prims(node)
        twig = [p for p in prims if p["name"].endswith("twig")][0]
        ymax = max(p["pos"][:, 1].max() for p in prims)
        trunk = [p for p in prims if "trunk" in p["name"]][0]
        base_ring = trunk["pos"][trunk["pos"][:, 1] < 0.6]
        txz = (base_ring[:, 0].mean(), base_ring[:, 2].mean()) if len(base_ring) else (0.0, 0.0)
        crown = crown_profile(twig["pos"][twig["idx"][:, 0]], txz)
        lods = []
        snag_lods = []
        for li, (vox, ttarget, btarget, dtarget, dens) in enumerate([(0.34, 1600, 4200, 900, 1.0), (0.95, 260, 700, 180, 1.0)]):
            mesh = Mesh()
            snag = Mesh()
            for p in prims:
                if p["name"].endswith("twig"):
                    continue
                if "trunk" in p["name"]:
                    t = ttarget
                elif "dead" in p["name"]:
                    t = dtarget
                else:
                    t = btarget
                if li == 0 or "trunk" in p["name"]:
                    wood_part(mesh, p, t, layers[p["mat"]], ymax)
                if li == 0 or "bark" not in p["name"]:
                    wood_part(snag, p, t, layers[p["mat"]], ymax, wind_scale=0.05)
            seed = zlib.crc32(f"{src}{var}{li}".encode()) & 0xFFFF
            twig_cards(mesh, twig, sprites, layers[twig["mat"]], vox, txz, crown, seed, dens)
            lods.append(mesh)
            snag_lods.append(snag)
        r = max(crown[2][1].max(), 1.0)
        add_model(f"{kind}_{var}", kind, lods, height=ymax, radius=r, impostor=True)
        if src.startswith("fir") and var in ("b", "c"):
            add_model(f"snag_{var}", "snag", snag_lods, height=ymax, radius=r * 0.6, impostor=True)
    return layers, sprites


def sapling(src, kind, twig_layer, sprites, bark_name):
    g = Gltf(src)
    for node in g.nodes():
        var = node["name"].split("_")[-1]
        prims = g.prims(node)
        wood = [p for p in prims if not ("twig" in p["name"])][0]
        twig = [p for p in prims if "twig" in p["name"]][0]
        path_c, _ = g.material_image(wood["mat"])
        path_n, _ = g.material_image(wood["mat"], "normal")
        bl = bark_layer(bark_name, path_c, path_n)
        ymax = max(p["pos"][:, 1].max() for p in prims)
        crown = crown_profile(twig["pos"][twig["idx"][:, 0]], (0.0, 0.0))
        lods = []
        for vox, t in [(0.085, 500), (0.2, 150)]:
            mesh = Mesh()
            wood_part(mesh, wood, t, bl, ymax, base_ao=0.7, wind_scale=0.3)
            twig_cards(mesh, twig, sprites, twig_layer, vox, (0.0, 0.0), crown, zlib.crc32(f"{src}{var}".encode()) & 0xFFFF)
            lods.append(mesh)
        add_model(f"{kind}_{var}", kind, lods, height=ymax, radius=crown[2][1].max(), impostor=False)


def prop(src, kind, targets, cls=MOSSY, node_filter=None, name=None, center=True, sink=0.0, scale=1.0):
    g = Gltf(src)
    nodes = g.nodes()
    if node_filter:
        nodes = [n for n in nodes if node_filter(n)]
    for k, node in enumerate(nodes):
        prims = g.prims(node)
        lods = []
        allp = np.concatenate([p["pos"] for p in prims])
        off = np.zeros(3)
        if center:
            off[0] = (allp[:, 0].min() + allp[:, 0].max()) * 0.5
            off[2] = (allp[:, 2].min() + allp[:, 2].max()) * 0.5
        off[1] = allp[:, 1].min() + sink * (allp[:, 1].max() - allp[:, 1].min())
        for t in targets:
            mesh = Mesh()
            for p in prims:
                path_c, _ = g.material_image(p["mat"])
                path_n, _ = g.material_image(p["mat"], "normal")
                lname = os.path.basename(path_c).replace("_diff_1k.jpg", "")
                bl = bark_layer(lname, path_c, path_n)
                q = dict(p)
                q["pos"] = (p["pos"] - off) * scale
                pp, nn, uv, idx = simplify(q, t)
                ao = np.clip(0.55 + 0.45 * pp[:, 1] / max(pp[:, 1].max(), 1e-3), 0.5, 1.0)
                mesh.add(pp, nn, uv, idx, bl, cls, ao)
            lods.append(mesh)
        nm = name or src
        nm = f"{nm}_{k}" if len(nodes) > 1 else nm
        span = (allp.max(0) - allp.min(0)) * scale
        add_model(nm, kind, lods, height=float(span[1]), radius=float(max(span[0], span[2]) * 0.5), impostor=False)


def fern():
    g = Gltf("fern_02")
    base = g.base
    layer = leaf_layer("fern", os.path.join(base, "textures", "fern_02_diff_1k.jpg"),
                       os.path.join(base, "textures", "fern_02_alpha_1k.png"),
                       os.path.join(base, "textures", "fern_02_nor_gl_1k.jpg"))
    # Ferns carpet the floor by the thousand, so they stay light: a few hundred
    # triangles close up and a sparse version further out.
    for k, node in enumerate(g.nodes()):
        prims = g.prims(node)
        lods = [Mesh(), Mesh()]
        for p in prims:
            pos = p["pos"].copy()
            off = np.array([(pos[:, 0].min() + pos[:, 0].max()) * 0.5, pos[:, 1].min(), (pos[:, 2].min() + pos[:, 2].max()) * 0.5])
            pos -= off
            q = dict(p)
            q["pos"] = pos
            for li, frac in enumerate((0.3, 0.08)):
                target = max(int(len(p["idx"]) * frac), 40 if li else 120)
                spos, snrm, suv, sidx = simplify(q, target)
                r = np.hypot(spos[:, 0], spos[:, 2])
                h = spos[:, 1] / max(spos[:, 1].max(), 1e-3)
                ao = 0.45 + 0.55 * np.clip(r / max(r.max(), 1e-3) * 0.6 + h * 0.6, 0, 1)
                lods[li].add(spos, snrm, suv, sidx, layer, FOLIAGE, ao, np.clip(r / max(r.max(), 1e-3), 0, 1))
        add_model(f"fern_{k}", "fern", lods, height=float(lods[0].pos[0][:, 1].max()), radius=0.5, impostor=False)


def card_plant(name, kind, layer, sprites, n_cards, height, spread, seed, ao_base=0.45, tilt=0.25):
    """Crossed vertical cards around a centre, used for grass tufts and dwarf shrubs."""
    rng = np.random.default_rng(seed)
    mesh = Mesh()
    P, N, UV, I, AO, WI = [], [], [], [], [], []
    for i in range(n_cards):
        spr = sprites[rng.integers(0, len(sprites))]
        sb, st, sw = np.array(spr[0]), np.array(spr[1]), spr[2]
        span = np.linalg.norm(st - sb)
        h = height * (0.7 + 0.5 * rng.random())
        w = h * (2 * sw / max(span, 1e-6))
        ang = rng.random() * math.pi + i * math.pi / max(n_cards, 1)
        d = np.array([math.cos(ang), 0, math.sin(ang)])
        off = np.array([rng.normal() * spread, 0, rng.normal() * spread])
        lean = np.array([rng.normal() * tilt, 1, rng.normal() * tilt])
        lean /= np.linalg.norm(lean)
        b = off
        t = off + lean * h
        quad = np.array([b - d * w * 0.5, b + d * w * 0.5, t + d * w * 0.5, t - d * w * 0.5])
        sdir = (st - sb) / max(span, 1e-6)
        sperp = np.array([-sdir[1], sdir[0]])
        quv = np.array([sb - sperp * sw, sb + sperp * sw, st + sperp * sw, st - sperp * sw])
        nrm = np.array([0.0, 1.0, 0.0]) * 0.6 + np.cross(d, lean) * 0.4
        nrm /= np.linalg.norm(nrm)
        P.append(quad)
        N.append(np.array([nrm * [1, 0.3, 1] + [0, 0.7, 0]] * 4))
        UV.append(quv)
        AO.append(np.array([ao_base, ao_base, 1.0, 1.0]))
        WI.append(np.array([0.0, 0.0, 1.0, 1.0]))
        I.append(np.array([0, 1, 2, 0, 2, 3]) + 4 * i)
    mesh.add(np.concatenate(P), np.concatenate(N), np.concatenate(UV), np.concatenate(I), layer, FOLIAGE,
             np.concatenate(AO), np.concatenate(WI))
    add_model(name, kind, [mesh], height=height, radius=spread * 2 + 0.2, impostor=False)


# ---------------------------------------------------------------- composited sprites


def leaf_cutouts(asset):
    base = acg(asset, f"{asset}_1K-JPG")
    color = Image.open(base + "_Color.jpg").convert("RGB")
    alpha = Image.open(base + "_Opacity.jpg").convert("L")
    a = np.asarray(alpha) > 128
    lab, n = ndimage.label(a)
    out = []
    for i in range(1, n + 1):
        ys, xs = np.nonzero(lab == i)
        if len(xs) < 2000:
            continue
        box = (xs.min(), ys.min(), xs.max() + 1, ys.max() + 1)
        c = color.crop(box)
        m = Image.fromarray(((lab[box[1]:box[3], box[0]:box[2]] == i) * 255).astype(np.uint8))
        leaf = c.copy()
        leaf.putalpha(m)
        out.append(leaf)
    return out


def tint(img, rgb, amount):
    arr = np.asarray(img).astype(np.float32)
    arr[..., :3] = arr[..., :3] * (1 - amount) + arr[..., :3] * np.array(rgb) * amount
    return Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))


def birch_sprites():
    """Birch twig sprites: a thin twig with photographed leaves (ambientCG LeafSet014) along it."""
    leaves = leaf_cutouts("LeafSet014")
    S = 1024
    canvas = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    rng = np.random.default_rng(11)
    cells = [(0, 0), (512, 0), (0, 512), (512, 512)]
    rects = []
    for cx, cy in cells:
        cell = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
        d = ImageDraw.Draw(cell)
        pts = []
        x, y = 256 + rng.normal() * 10, 500
        for k in range(12):
            pts.append((x, y))
            x += rng.normal() * 9
            y -= 40
        d.line(pts, fill=(70, 55, 40, 255), width=4)
        order = list(range(len(pts)))[1:]
        for k in order:
            for side in (-1, 1):
                if rng.random() < 0.25:
                    continue
                leaf = leaves[rng.integers(0, len(leaves))]
                s = rng.uniform(0.17, 0.24) * (1.0 - k / 30)
                lw = max(8, int(leaf.width * s))
                lh = max(8, int(leaf.height * s))
                l = leaf.resize((lw, lh), Image.LANCZOS)
                l = tint(l, (0.85, 1.05, 0.7), rng.uniform(0.0, 0.5))
                ang = side * rng.uniform(25, 70)
                l = l.rotate(ang, expand=True, resample=Image.BICUBIC)
                px, py = pts[k]
                ox = int(px + side * l.width * 0.38 - l.width / 2)
                oy = int(py - l.height * 0.75)
                cell.alpha_composite(l, (max(0, ox), max(0, oy)))
        top = pts[-1]
        tl = leaves[rng.integers(0, len(leaves))]
        tl = tl.resize((int(tl.width * 0.18), int(tl.height * 0.18)), Image.LANCZOS)
        cell.alpha_composite(tl, (int(top[0] - tl.width / 2), max(0, int(top[1] - tl.height * 0.9))))
        canvas.alpha_composite(cell, (cx, cy))
        rects.append((np.array([(cx + 256) / S, (cy + 505) / S]), np.array([(cx + 256) / S, (cy + 20) / S]), 220 / S, 1))
    color = canvas.convert("RGB")
    alpha = canvas.getchannel("A")
    normal = normal_from_height(color.convert("L").filter(ImageFilter.GaussianBlur(1.5)), 1.5)
    layer = LEAF.add("birch_leaves", color, normal, alpha)
    return layer, rects


def grass_sprites():
    """Grass tufts drawn blade by blade: tapered, curved, dark at the base and pale at
    the tips, with a few dry blades and seed stalks. Soft and airy instead of the
    photographed cut-out clumps."""
    S = 1024
    cells = 2
    cw = S // cells
    canvas = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    rng = np.random.default_rng(9)
    rects = []
    for ci in range(cells):
        cell = Image.new("RGBA", (cw, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(cell)
        blades = 46 + ci * 10
        for b in range(blades):
            x0 = cw / 2 + rng.normal() * cw * 0.14
            length = rng.uniform(0.3, 0.9) * S * (0.8 + 0.1 * ci)
            lean = rng.normal() * 0.42
            bend = rng.normal() * 0.5
            dry = rng.random() < 0.14
            w0 = rng.uniform(4.0, 7.0)
            base = np.array([44, 52, 28]) * rng.uniform(0.8, 1.1)
            tip = np.array([160, 150, 98]) if dry else np.array([112, 122, 66]) * rng.uniform(0.85, 1.15)
            steps = 14
            # Keep every blade inside its cell; a clipped blade shows as a hard vertical edge.
            room = cw / 2 - 12 - abs(x0 - cw / 2)
            reach = max(abs(math.sin(lean + bend * t * t)) for t in np.linspace(0, 1, 8)) * length
            if reach > room:
                k_s = room / max(reach, 1e-3)
                lean *= k_s
                bend *= k_s
            prev = None
            for k in range(steps + 1):
                t = k / steps
                ang = lean + bend * t * t
                x = x0 + math.sin(ang) * length * t
                y = S - 2 - math.cos(ang) * length * t
                w = max(w0 * (1.0 - t) ** 0.8, 0.6)
                nx, ny = math.cos(ang), math.sin(ang)
                pts = ((x - nx * w, y - ny * w), (x + nx * w, y + ny * w))
                if prev is not None:
                    c = base + (tip - base) * min(t * 1.3, 1.0)
                    fill = tuple(int(v) for v in np.clip(c, 0, 255)) + (255,)
                    d.polygon([prev[0], prev[1], pts[1], pts[0]], fill=fill)
                prev = pts
        for s in range(1 + ci % 2):
            x0 = cw / 2 + rng.normal() * cw * 0.1
            top = S - rng.uniform(0.75, 0.97) * S
            ang = rng.normal() * 0.15
            xt = x0 + math.sin(ang) * (S - top)
            d.line([(x0, S - 2), (xt, top)], fill=(120, 118, 70, 255), width=3)
            for k in range(14):
                t = k / 14
                px = xt + (x0 - xt) * t * 0.25 + rng.normal() * 4
                py = top + (S - top) * t * 0.25
                d.ellipse([px - 2, py - 4, px + 2, py + 4], fill=(140, 132, 88, 255))
        canvas.alpha_composite(cell, (ci * cw, 0))
        cx = (ci * cw + cw / 2) / S
        rects.append((np.array([cx, 1.0]), np.array([cx, 0.03]), (cw / 2 - 4) / S, 1))
    color = canvas.convert("RGB")
    alpha = canvas.getchannel("A")
    normal = normal_from_height(color.convert("L").filter(ImageFilter.GaussianBlur(1.0)), 1.0)
    layer = LEAF.add("grass", color, normal, alpha)
    return layer, rects


def blueberry_sprites():
    """Bilberry sprigs: thin green stems with small photographed leaves (ambientCG LeafSet009)."""
    leaves = leaf_cutouts("LeafSet009")
    S = 1024
    canvas = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    rng = np.random.default_rng(5)
    rects = []
    for cx in (0, 512):
        cell = Image.new("RGBA", (512, 1024), (0, 0, 0, 0))
        d = ImageDraw.Draw(cell)
        # Dense, branched and dark: a bilberry patch reads as a low mat of small leaves, not as sprigs.
        stems = []
        for stem in range(8):
            x = 256 + rng.normal() * 55
            ang = -math.pi / 2 + rng.normal() * 0.22
            stems.append((x, 1020.0, ang, rng.uniform(380, 760), 12))
        while stems:
            x, y, ang, length, steps = stems.pop()
            pts = [(x, y)]
            for k in range(steps):
                ang += rng.normal() * 0.16
                x += math.cos(ang) * length / steps
                y += math.sin(ang) * length / steps
                pts.append((x, y))
                if steps > 6 and k > 3 and rng.random() < 0.12:
                    side = rng.choice([-1.0, 1.0])
                    stems.append((x, y, ang + side * rng.uniform(0.5, 0.9), length * 0.4, 6))
            d.line(pts, fill=(48, 66, 32, 255), width=5)
            for k in range(1, len(pts)):
                for side in (-1, 1):
                    if rng.random() < 0.5:
                        continue
                    leaf = leaves[rng.integers(0, len(leaves))]
                    s = rng.uniform(0.1, 0.15)
                    l = leaf.resize((max(6, int(leaf.width * s)), max(6, int(leaf.height * s))), Image.LANCZOS)
                    l = tint(l, (0.5, 0.72, 0.4), rng.uniform(0.55, 0.85))
                    l = l.rotate(side * rng.uniform(20, 70), expand=True, resample=Image.BICUBIC)
                    px, py = pts[k]
                    px += side * l.width * 0.3
                    if not (l.width / 2 < px < 512 - l.width / 2 and l.height / 2 < py < 1024 - l.height / 2):
                        continue
                    cell.alpha_composite(l, (int(np.clip(px - l.width / 2, 0, 512 - l.width)), int(np.clip(py - l.height / 2, 0, 1024 - l.height))))
                if rng.random() < 0.04:
                    r = rng.uniform(7, 10)
                    bx, by = pts[k][0] + rng.normal() * 12, pts[k][1] + 14
                    d.ellipse([bx - r, by - r, bx + r, by + r], fill=(30, 34, 70, 255))
        canvas.alpha_composite(cell, (cx, 0))
        rects.append((np.array([(cx + 256) / S, 1.0]), np.array([(cx + 256) / S, 0.08]), 250 / S, 1))
    color = canvas.convert("RGB")
    alpha = canvas.getchannel("A")
    normal = normal_from_height(color.convert("L").filter(ImageFilter.GaussianBlur(1.5)), 1.2)
    layer = LEAF.add("bilberry", color, normal, alpha)
    return layer, rects


def birch_bark():
    """Birch bark from ambientCG Bark009, whitened, with dark lenticels painted across it."""
    base = acg("Bark009", "Bark009_1K-JPG")
    c = np.asarray(Image.open(base + "_Color.jpg").convert("RGB").resize((BARK_SIZE, BARK_SIZE)), np.float32)
    lum = c.mean(2, keepdims=True)
    c = np.clip(lum * 0.25 + 175 + (c - lum) * 0.2, 0, 255) * np.array([1.0, 0.99, 0.95])
    img = Image.fromarray(c.astype(np.uint8))
    d = ImageDraw.Draw(img)
    rng = np.random.default_rng(3)
    S = BARK_SIZE
    for _ in range(140):
        x = rng.uniform(0, S)
        y = rng.uniform(0, S)
        w = rng.uniform(6, 34)
        h = rng.uniform(1.5, 4)
        g = int(rng.uniform(25, 70))
        for dx in (-S, 0, S):
            d.ellipse([x + dx - w, y - h, x + dx + w, y + h], fill=(g, g - 5, g - 8))
    for _ in range(10):
        x = rng.uniform(0, S)
        y = rng.uniform(0, S)
        pts = [(x + rng.normal() * 30, y + rng.normal() * 30) for _ in range(6)]
        d.polygon(pts, fill=(38, 34, 30))
    img = img.filter(ImageFilter.GaussianBlur(0.6))
    normal = Image.open(base + "_NormalGL.jpg").convert("RGB")
    return BARK.add("birch", img, normal)


def tube(mesh, pts, radii, layer, sides, ao_fn, wind_fn, uv_scale):
    pts = np.asarray(pts, np.float64)
    n = len(pts)
    P, N, UV, AO, WI = [], [], [], [], []
    vlen = 0.0
    for i in range(n):
        t = pts[min(i + 1, n - 1)] - pts[max(i - 1, 0)]
        t /= max(np.linalg.norm(t), 1e-6)
        a = np.cross(t, [0.3, 0.1, 1.0]) if abs(t[1]) > 0.9 else np.cross(t, [0, 1, 0])
        a /= np.linalg.norm(a)
        b = np.cross(t, a)
        if i > 0:
            vlen += np.linalg.norm(pts[i] - pts[i - 1])
        for s in range(sides + 1):
            ang = s / sides * 2 * math.pi
            dirv = a * math.cos(ang) + b * math.sin(ang)
            P.append(pts[i] + dirv * radii[i])
            N.append(dirv)
            UV.append([s / sides * uv_scale[0], vlen * uv_scale[1]])
            AO.append(ao_fn(pts[i]))
            WI.append(wind_fn(pts[i]))
    I = []
    for i in range(n - 1):
        for s in range(sides):
            a0 = i * (sides + 1) + s
            b0 = a0 + sides + 1
            I += [a0, b0, a0 + 1, a0 + 1, b0, b0 + 1]
    mesh.add(np.array(P), np.array(N), np.array(UV), np.array(I), layer, OPAQUE, np.array(AO), np.array(WI))


def birch_model(var, bark_layer_i, leaf_layer_i, rects, lod_detail):
    rng = np.random.default_rng(100 + var)
    H = rng.uniform(13.5, 17.0)
    lean = rng.normal(0, 0.03, 2)
    trunk = []
    radii = []
    steps = 18
    for i in range(steps + 1):
        t = i / steps
        x = lean[0] * t * H + math.sin(t * 3.1 + var) * 0.18 * t
        z = lean[1] * t * H + math.cos(t * 2.3 + var) * 0.14 * t
        trunk.append([x, t * H, z])
        radii.append(0.2 * (1 - t) ** 1.1 + 0.025)
    lods = []
    for detail in lod_detail:
        mesh = Mesh()
        sides = 9 if detail else 5
        tube(mesh, trunk, radii, bark_layer_i, sides, lambda p: 0.55 + 0.45 * min(1, p[1] / 6), lambda p: p[1] / H * 0.12, (1.0, 0.45))
        leaves_P, leaves_N, leaves_UV, leaves_I, leaves_AO, leaves_W = [], [], [], [], [], []
        nb = 22 if detail else 12
        cards = 0
        brng = np.random.default_rng(200 + var)
        for b in range(nb):
            t0 = brng.uniform(0.32, 0.92)
            i0 = int(t0 * steps)
            p0 = np.array(trunk[i0])
            az = brng.uniform(0, 2 * math.pi)
            up = brng.uniform(0.35, 0.8)
            L = (1 - t0) * H * brng.uniform(0.35, 0.6) + 0.8
            pts = [p0]
            dirv = np.array([math.cos(az), up, math.sin(az)])
            dirv /= np.linalg.norm(dirv)
            segs = 6
            for k in range(segs):
                dirv = dirv + np.array([0, -0.12, 0]) + brng.normal(0, 0.08, 3)
                dirv /= np.linalg.norm(dirv)
                pts.append(pts[-1] + dirv * L / segs)
            rr = [radii[i0] * 0.45 * (1 - k / (segs + 1)) + 0.008 for k in range(segs + 1)]
            if detail:
                tube(mesh, pts, rr, bark_layer_i, 4, lambda p: 0.6, lambda p: 0.4, (0.5, 0.6))
            # Hanging twigs with leaves along the outer half of the branch.
            ntw = 9 if detail else 4
            for k in range(ntw):
                s = brng.uniform(0.35, 1.0)
                j = min(int(s * segs), segs - 1)
                q = pts[j] + (pts[j + 1] - pts[j]) * brng.random()
                hang = np.array([brng.normal(0, 0.4), -1.0, brng.normal(0, 0.4)]) + dirv * 0.5
                hang /= np.linalg.norm(hang)
                size = brng.uniform(0.7, 1.1) * (1.0 if detail else 1.6)
                side = np.cross(hang, [0.0, 1.0, 0.0]) + brng.normal(0, 0.3, 3)
                side /= max(np.linalg.norm(side), 1e-6)
                spr = rects[brng.integers(0, len(rects))]
                sb, st, sw = spr[0], spr[1], spr[2]
                span = np.linalg.norm(st - sb)
                w = size * (2 * sw / span)
                base = q
                tip = q + hang * size
                quad = np.array([base - side * w / 2, base + side * w / 2, tip + side * w / 2, tip - side * w / 2])
                sdir = (st - sb) / span
                sperp = np.array([-sdir[1], sdir[0]])
                quv = np.array([sb - sperp * sw, sb + sperp * sw, st + sperp * sw, st - sperp * sw])
                out = (q - np.array([0, q[1], 0]))
                out = out / max(np.linalg.norm(out), 1e-6) * 0.7 + np.array([0, 0.5, 0])
                out /= np.linalg.norm(out)
                rr_ = np.hypot(q[0], q[2])
                ao = np.clip(0.35 + 0.5 * rr_ / 3.5 + 0.2 * q[1] / H, 0.25, 1)
                leaves_P.append(quad)
                leaves_N.append(np.repeat(out[None], 4, 0))
                leaves_UV.append(quv)
                leaves_AO.append(np.full(4, ao))
                leaves_W.append(np.array([0.6, 0.6, 1.0, 1.0]))
                leaves_I.append(np.array([0, 1, 2, 0, 2, 3]) + 4 * cards)
                cards += 1
        mesh.add(np.concatenate(leaves_P), np.concatenate(leaves_N), np.concatenate(leaves_UV), np.concatenate(leaves_I),
                 leaf_layer_i, FOLIAGE, np.concatenate(leaves_AO), np.concatenate(leaves_W))
        lods.append(mesh)
    add_model(f"birch_{var}", "birch", lods, height=H, radius=3.5, impostor=True)


# ---------------------------------------------------------------- output


def write_models():
    blob = bytearray()
    header = bytearray()
    header += b"SKG2"
    header += struct.pack("<I", len(MODELS))
    data = bytearray()
    for name, kind, lods, meta in MODELS:
        nb = name.encode()
        header += struct.pack("<B", len(nb)) + nb
        header += struct.pack("<fff", meta.get("height", 1.0), meta.get("radius", 1.0), 1.0 if meta.get("impostor") else 0.0)
        header += struct.pack("<I", len(lods))
        for m in lods:
            vb, ib, nv, ni, _ = m.pack()
            while len(data) % 4:
                data += b"\0"
            voff = len(data)
            data += vb
            while len(data) % 4:
                data += b"\0"
            ioff = len(data)
            data += ib
            header += struct.pack("<IIII", nv, ni, voff, ioff)
    while len(header) % 4:
        header += b"\0"
    blob = struct.pack("<I", len(header)) + header + data
    path = os.path.join(OUT, "models.bin")
    open(path, "wb").write(blob)
    print("models.bin", len(blob) // 1024, "KiB", flush=True)


def write_gen():
    def arr(name, files):
        s = f"pub const {name}: [(&str, &str); {len(files)}] = [\n"
        for c, n in files:
            s += f'    ("{c}", "{n}"),\n'
        return s + "];\n"

    s = "//! Generated by tools/assets/build.py. Do not edit.\n\n"
    s += arr("GROUND", GROUND.files)
    s += arr("BARK", BARK.files)
    s += arr("LEAF", LEAF.files)
    s += f"pub const MODEL_NAMES: [&str; {len(MODELS)}] = [\n"
    for name, *_ in MODELS:
        s += f'    "{name}",\n'
    s += "];\n"
    s += f"pub const SOUNDS: [&str; {len(SOUNDS)}] = [\n"
    for f in SOUNDS:
        s += f'    "{f}",\n'
    s += "];\n"
    open(GEN, "w").write(s)


SOUNDS = []


def build_sounds():
    k = os.path.join(CACHE, "kenney")
    sets = [
        ("forest", [os.path.join(k, "impact-sounds", "Audio", f"footstep_grass_00{i}.ogg") for i in range(5)]),
        ("path", [os.path.join(k, "rpg-audio", "Audio", f"footstep0{i}.ogg") for i in range(10)]),
        ("gravel", [os.path.join(k, "impact-sounds", "Audio", f"footstep_snow_00{i}.ogg") for i in range(5)]),
        ("asphalt", [os.path.join(k, "impact-sounds", "Audio", f"footstep_concrete_00{i}.ogg") for i in range(5)]),
    ]
    os.makedirs(os.path.join(OUT, "sfx"), exist_ok=True)
    for surface, files in sets:
        for i, f in enumerate(files):
            rel = f"sfx/{surface}_{i}.mp3"
            subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", f, "-ac", "1", "-ar", "44100", "-b:a", "64k",
                            os.path.join(OUT, rel)], check=True)
            SOUNDS.append(rel)


def main():
    os.makedirs(OUT, exist_ok=True)
    only = set(sys.argv[1:])
    print("ground", flush=True)
    build_ground()
    print("conifers", flush=True)
    _, fir_sprites = conifer("fir_tree_01", (0.28, 0.0, 1.0, 0.82), "fir", "spruce")
    fir_twig = LEAF.names.index("fir_twig")
    _, pine_sprites = conifer("pine_tree_01", (0.0, 0.0, 1.0, 0.62), "pine", "pine")
    pine_twig = LEAF.names.index("pine_twig")
    print("saplings", flush=True)
    sapling("fir_sapling", "spruce_young", fir_twig, fir_sprites, "fir_sapling_branches")
    sapling("pine_sapling_small", "pine_young", pine_twig, pine_sprites, "pine_sapling_bark")
    print("birch", flush=True)
    bl = birch_bark()
    ll, rects = birch_sprites()
    for v in range(3):
        birch_model(v, bl, ll, rects, [True, False])
    print("props", flush=True)
    prop("dead_tree_trunk_02", "log", [5000, 900], name="log_thick")
    prop("dead_tree_trunk", "log", [3500, 600], name="log_thin")
    prop("tree_stump_01", "stump", [2600, 500], sink=0.15)
    prop("tree_stump_02", "stump", [2600, 500], sink=0.15)
    prop("rock_moss_set_01", "rock", [1800, 400], sink=0.25)
    prop("rock_moss_set_02", "rock", [1800, 400], sink=0.1)
    prop("boulder_01", "boulder", [3500, 700], sink=0.1)
    prop("dry_branches_medium_01", "branches", [1200], cls=OPAQUE)
    prop("pine_roots", "roots", [2200], cls=OPAQUE, sink=0.2)
    print("ground cover", flush=True)
    fern()
    gl, tufts = grass_sprites()
    for k in range(3):
        card_plant(f"grass_{k}", "grass", gl, tufts, 4, 0.34 + 0.1 * k, 0.1, 40 + k, ao_base=0.62, tilt=0.18)
    bb, brects = blueberry_sprites()
    for k in range(3):
        card_plant(f"bilberry_{k}", "bilberry", bb, brects, 5, 0.32 + 0.06 * k, 0.12, 60 + k, ao_base=0.35, tilt=0.15)
    print("sounds", flush=True)
    build_sounds()
    write_models()
    write_gen()
    total = 0
    for dp, _, fs in os.walk(OUT):
        for f in fs:
            total += os.path.getsize(os.path.join(dp, f))
    print("total assets", total // 1024, "KiB")


if __name__ == "__main__":
    main()
