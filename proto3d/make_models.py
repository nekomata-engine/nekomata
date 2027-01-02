#!/usr/bin/env python3
"""Makes floor.glb and level.glb of the 3D prototype (numpy and Pillow).

Their output is committed, so nobody needs this to build. Both files and this
script are the prototype's own work, free to use. level.glb has exactly
50,000 triangles, in 4 materials and pieces small enough to be culled.
"""
import io, json, struct, sys
from pathlib import Path
import numpy as np
from PIL import Image

OUT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).parent / "game/models")
rng = np.random.default_rng(735)


def grid(n, m, f):
    """A surface of n by m quads: f(u, v) gives positions and normals."""
    u, v = np.meshgrid(np.linspace(0, 1, n + 1), np.linspace(0, 1, m + 1), indexing="ij")
    p, nrm = f(u.ravel(), v.ravel())
    i, j = np.meshgrid(np.arange(n), np.arange(m), indexing="ij")
    a = (i * (m + 1) + j).ravel()
    b, c, d = a + 1, a + m + 1, a + m + 2
    idx = np.stack([a, b, c, b, d, c], 1).reshape(-1, 3)
    t = p[idx]
    face = np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0])
    flip = (face * nrm[idx[:, 0]]).sum(1) < 0
    idx[flip] = idx[flip][:, ::-1]
    return p, nrm, idx


def plane(origin, du, dv, n, m, normal):
    o, du, dv = map(np.asarray, (origin, du, dv))
    return grid(n, m, lambda u, v: (o + u[:, None] * du + v[:, None] * dv, np.tile(normal, (len(u), 1))))


def box(x, y, z, w, h, d, n=1):
    """Standing on y, without its bottom: 10 n^2 triangles."""
    x0, x1, z0, z1, y1 = x - w / 2, x + w / 2, z - d / 2, z + d / 2, y + h
    return join([
        plane((x0, y1, z0), (w, 0, 0), (0, 0, d), n, n, (0, 1, 0)),
        plane((x0, y, z0), (w, 0, 0), (0, h, 0), n, n, (0, 0, -1)),
        plane((x0, y, z1), (w, 0, 0), (0, h, 0), n, n, (0, 0, 1)),
        plane((x0, y, z0), (0, 0, d), (0, h, 0), n, n, (-1, 0, 0)),
        plane((x1, y, z0), (0, 0, d), (0, h, 0), n, n, (1, 0, 0)),
    ])


def turned(x, z, profile, sides):
    """A shape turned on a lathe: profile is [(height, radius)...]."""
    h, r = np.array(profile).T
    def f(u, v):
        k = v * (len(h) - 1)
        y, rad = np.interp(k, range(len(h)), h), np.interp(k, range(len(h)), r)
        a = u * 2 * np.pi
        slope = np.interp(k, range(len(h)), np.gradient(r, h + np.arange(len(h)) * 1e-6))
        nrm = np.stack([np.cos(a), -slope, np.sin(a)], 1)
        nrm /= np.linalg.norm(nrm, axis=1)[:, None]
        return np.stack([x + rad * np.cos(a), y, z + rad * np.sin(a)], 1), nrm
    return grid(sides, len(h) - 1, f)


def ball(x, y, z, r, n, m):
    def f(u, v):
        a, b = u * 2 * np.pi, (v * 0.998 + 0.001) * np.pi
        d = np.stack([np.sin(b) * np.cos(a), np.cos(b), np.sin(b) * np.sin(a)], 1)
        return np.array([x, y, z]) + r * d, d
    return grid(n, m, f)


def join(parts):
    ps, ns, ids, at = [], [], [], 0
    for p, n, i in parts:
        ps.append(p); ns.append(n); ids.append(i + at); at += len(p)
    return np.concatenate(ps), np.concatenate(ns), np.concatenate(ids)


def uv(p, n, size):
    """The picture is laid on from the side a surface faces."""
    a = np.abs(n)
    x, y, z = a[:, 0], a[:, 1], a[:, 2]
    return np.where((y >= x) & (y >= z), np.stack([p[:, 0], p[:, 2]]),
                    np.where(x > z, np.stack([p[:, 2], -p[:, 1]]), np.stack([p[:, 0], -p[:, 1]]))).T / size


def noise(size, cells):
    """Repeating smooth noise from 0 to 1."""
    out, total = np.zeros((size, size)), 0
    while cells <= size // 2:
        g = rng.random((cells, cells))
        t = np.arange(size) * cells / size
        i, f = t.astype(int), t % 1
        f = f * f * (3 - 2 * f)
        j = (i + 1) % cells
        rows = g[i] * (1 - f)[:, None] + g[j] * f[:, None]
        out += (rows[:, i] * (1 - f) + rows[:, j] * f) / cells
        total += 1 / cells
        cells *= 2
    return out / total


def png(rgb):
    b = io.BytesIO()
    Image.fromarray((np.clip(rgb, 0, 1) * 255).astype(np.uint8)).save(b, "PNG", optimize=True)
    return b.getvalue()


def checker():
    y, x = np.mgrid[:256, :256]
    light = ((x // 128 + y // 128) % 2)[..., None]
    c = np.where(light, (0.62, 0.64, 0.66), (0.40, 0.43, 0.47)) * (0.9 + 0.2 * noise(256, 8))[..., None]
    edge = (x % 128 < 2) | (y % 128 < 2)
    c[edge] *= 0.7
    return png(c)


def grass():
    n = noise(256, 4)[..., None]
    fine = noise(256, 64)[..., None]
    return png((np.array((0.20, 0.30, 0.11)) * (1 - n) + np.array((0.42, 0.46, 0.20)) * n) * (0.7 + 0.6 * fine))


def stone():
    y, x = np.mgrid[:256, :256]
    row = y // 64
    bx = (x + row % 2 * 64) % 256
    tone = rng.random((4, 2))[row, bx // 128][..., None]
    c = (np.array((0.55, 0.52, 0.47)) + 0.12 * (tone - 0.5)) * (0.75 + 0.5 * noise(256, 16))[..., None]
    c[(y % 64 < 4) | (bx % 128 < 4)] *= 0.55
    return png(c)


def glb(path, materials, meshes):
    """materials: name -> (png or None, color, metal, rough, glow). meshes: (name, material, shape, picture size)."""
    blob, views, accessors = bytearray(), [], []
    def view(data, target=None):
        while len(blob) % 4: blob.append(0)
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data), **({"target": target} if target else {})})
        blob.extend(data)
        return len(views) - 1
    def accessor(a, kind, comp, target, **more):
        accessors.append({"bufferView": view(a.tobytes(), target), "componentType": comp, "count": len(a) if kind != "SCALAR" else a.size, "type": kind, **more})
        return len(accessors) - 1
    images, textures, mats, index = [], [], [], {}
    for name, (pic, color, metal, rough, glow) in materials.items():
        index[name] = len(mats)
        pbr = {"baseColorFactor": [*color, 1], "metallicFactor": metal, "roughnessFactor": rough}
        if pic:
            images.append({"bufferView": view(pic), "mimeType": "image/png"})
            textures.append({"source": len(images) - 1, "sampler": 0})
            pbr["baseColorTexture"] = {"index": len(textures) - 1}
        mats.append({"name": name, "pbrMetallicRoughness": pbr, "emissiveFactor": list(glow)})
    out, total = [], 0
    for name, mat, (p, n, i), size in meshes:
        p, n = p.astype("<f4"), n.astype("<f4")
        t = (size(p) if callable(size) else uv(p, n, size)).astype("<f4")
        total += len(i)
        out.append({"name": name, "primitives": [{"material": index[mat], "indices": accessor(i.ravel().astype("<u4"), "SCALAR", 5125, 34963),
            "attributes": {"POSITION": accessor(p, "VEC3", 5126, 34962, min=p.min(0).tolist(), max=p.max(0).tolist()),
                           "NORMAL": accessor(n, "VEC3", 5126, 34962), "TEXCOORD_0": accessor(t, "VEC2", 5126, 34962)}}]})
    while len(blob) % 4: blob.append(0)
    doc = {"asset": {"version": "2.0", "generator": "nekomata proto3d/make_models.py", "copyright": "CC0"},
           "scene": 0, "scenes": [{"nodes": list(range(len(out)))}], "nodes": [{"mesh": k, "name": m["name"]} for k, m in enumerate(out)],
           "meshes": out, "materials": mats, "images": images, "textures": textures,
           "samplers": [{"magFilter": 9729, "minFilter": 9987}], "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(blob)}]}
    if not images:
        for k in ("images", "textures", "samplers"): del doc[k]
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    path.write_bytes(struct.pack("<4sIIII", b"glTF", 2, 28 + len(text) + len(blob), len(text), 0x4E4F534A) + text
                     + struct.pack("<II", len(blob), 0x004E4942) + blob)
    print(f"{path.name}: {total} triangles, {sum(len(m[2][0]) for m in meshes)} vertices, {path.stat().st_size} bytes")
    return total


def floor():
    glb(OUT / "floor.glb", {"floor": (checker(), (1, 1, 1), 0, 0.75, (0, 0, 0))},
        [("floor", "floor", plane((-12, 0, -12), (24, 0, 0), (0, 0, 24), 1, 1, (0, 1, 0)), 2.0)])


def height(x, z):
    """Flat in the middle, hills outside the walls."""
    d = np.maximum(np.maximum(np.abs(x), np.abs(z)) - 27, 0)
    return (1 - np.cos(np.minimum(d / 16, 1) * np.pi)) * (1.6 + 1.1 * np.sin(x * 0.31) * np.cos(z * 0.27) + 0.5 * np.sin(x * 0.9 + z * 0.7))


def level():
    meshes = []
    # 8 x 8 pieces of 16 x 16 quads: 32,768 triangles, 96 units wide.
    for a in range(8):
        for b in range(8):
            def f(u, v, a=a, b=b):
                x, z = -48 + 12 * (a + u), -48 + 12 * (b + v)
                e = 0.05
                n = np.stack([-(height(x + e, z) - height(x - e, z)) / (2 * e), np.ones_like(x), -(height(x, z + e) - height(x, z - e)) / (2 * e)], 1)
                return np.stack([x, height(x, z), z], 1), n / np.linalg.norm(n, axis=1)[:, None]
            meshes.append((f"ground {a} {b}", "grass", grid(16, 16, f), 4.0))
    # Four walls around the yard, each with a tooth every 3 units.
    for name, cx, cz, w, d in [("south", 0, 24.5, 50, 1), ("north", 0, -24.5, 50, 1), ("east", 24.5, 0, 1, 48), ("west", -24.5, 0, 1, 48)]:
        parts = [box(cx, 0, cz, w, 3.2, d, 4)]
        for k in range(16):
            t = -22.5 + 3 * k
            parts.append(box(cx + (t if w > d else 0), 3.2, cz + (t if d > w else 0), 1.4 if w > d else 1, 0.8, 1.4 if d > w else 1))
        meshes.append((f"wall {name}", "stone", join(parts), 2.0))
    # Two rows of columns: 16, each 24 sides by 8 rings and a cap.
    shape = [(0, .75), (.3, .75), (.35, .55), (.6, .46), (2.2, .43), (3.9, .40), (4.05, .55), (4.2, .7), (4.5, .7)]
    for k in range(16):
        x, z = (-7 if k % 2 else 7), -17.5 + 5 * (k // 2)
        wrap = lambda p, x=x, z=z: np.stack([np.arctan2(p[:, 2] - z, p[:, 0] - x) * 2 / np.pi, -p[:, 1] / 2], 1)
        column = turned(x, z, shape, 24)
        # The seam, where the angle jumps back: the last side goes on instead.
        seam = lambda p, w=wrap: w(p) + np.stack([np.where(np.arange(len(p)) >= 12.5 * 9, 4.0, 0.0), 0 * p[:, 0]], 1)
        meshes.append((f"column {k}", "stone", column, seam))
        meshes.append((f"capital {k}", "stone", join([box(x, 4.5, z, 1.5, .35, 1.5), plane((x - .75, 4.5, z - .75), (1.5, 0, 0), (0, 0, 1.5), 1, 1, (0, -1, 0))]), 2.0))
    # Crates, and balls of metal on stands.
    for k in range(20):
        side = -1 if k % 2 else 1
        x, z, s = side * (12 + 2.1 * (k // 2 % 5)), -15 + 3.1 * (k // 2) + .5 * np.sin(k), .9 + .5 * ((k * 7) % 5) / 5
        meshes.append((f"crate {k}", "stone" if k % 3 else "metal", box(x, 0, z, s, s, s, 2), 1.5))
    for k in range(4):
        x, z = (-3.5 if k % 2 else 3.5), -9 + 18 * (k // 2)
        meshes.append((f"stand {k}", "stone", box(x, 0, z, .9, .8, .9, 2), 1.5))
        meshes.append((f"ball {k}", "metal", ball(x, 1.35, z, .55, 32, 20), 1.0))
    # The lamps' glass: `main.lua` puts the four lights at these places.
    for k, (x, z) in enumerate([(-5, -6), (5, -6), (-5, 6), (5, 6)]):
        meshes.append((f"lamp post {k}", "metal", turned(x, z, [(0, .12), (.1, .12), (.15, .05), (2.5, .05), (2.55, .12)], 12), 1.0))
        meshes.append((f"lamp {k}", "glow", ball(x, 2.75, z, .17, 16, 10), 1.0))
    # The rest of the 50,000: stones on the hills.
    left = 50000 - sum(len(m[2][2]) for m in meshes)
    assert left > 0, left
    stones = []
    per = 2 * 12 * 8
    while left >= per:
        a, r = rng.random() * 2 * np.pi, 31 + 14 * rng.random()
        x, z = r * np.cos(a) * 1.05, r * np.sin(a) * 1.05
        if max(abs(x), abs(z)) < 27: continue
        s = .3 + .9 * rng.random()
        stones.append(ball(x, height(x, z) + s * .3, z, s, 12, 8)); left -= per
    for k in range(0, len(stones), 4):
        meshes.append((f"stones {k // 4}", "stone", join(stones[k:k + 4]), 2.0))
    # To the exact number, a strip of ground below all.
    if left:
        assert left % 2 == 0
        meshes.append(("rest", "stone", plane((-4, -1, -4), (8, 0, 0), (0, 0, 8), left // 2, 1, (0, 1, 0)), 2.0))
    total = glb(OUT / "level.glb", {
        "grass": (grass(), (1, 1, 1), 0, 0.95, (0, 0, 0)),
        "stone": (stone(), (1, 1, 1), 0, 0.85, (0, 0, 0)),
        "metal": (None, (0.90, 0.72, 0.42), 1, 0.25, (0, 0, 0)),
        "glow": (None, (1, 0.9, 0.7), 0, 0.5, (1, 0.85, 0.6)),
    }, meshes)
    assert total == 50000, total


OUT.mkdir(parents=True, exist_ok=True)
floor()
level()
