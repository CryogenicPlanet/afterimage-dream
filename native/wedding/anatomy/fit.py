"""Bind MakeHuman hm08 wardrobe assets to a shared game skeleton, offline only."""

from dataclasses import dataclass
from functools import lru_cache
import json
import gzip
import re

import numpy as np


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


@lru_cache(None)
def obj(path):
    # Preserve the separate texture index. The normals should be shared over UV seams.
    verts, uv, faces, groups = [], [], [], {}
    group = "default"
    for line in path.read_text(errors="replace").splitlines():
        if line.startswith("v "):
            verts.append([float(v) for v in line.split()[1:4]])
        elif line.startswith("vt "):
            u, v = map(float, line.split()[1:3])
            uv.append([u, 1 - v])
        elif line.startswith("g "):
            group = line.split()[1]
        elif line.startswith("f "):
            face = [
                tuple(int(i) - 1 for i in w.split("/")[:2]) for w in line.split()[1:]
            ]
            if group.startswith("joint-"):
                groups.setdefault(group, set()).update(v[0] for v in face)
            if path.name != "base.obj" or group == "body":
                for j in range(2, len(face)):
                    faces.append([face[0], face[j - 1], face[j]])
    return np.asarray(verts), np.asarray(uv), np.asarray(faces), groups


def collapse(bone):
    # Three finger segments in each hand flex together. Keep thumb opposition.
    if bone.startswith(("ring_", "index_", "pinky_")):
        return "middle_" + bone.rsplit("_", 2)[1] + "_" + bone[-1]
    if bone.startswith("ball_"):
        return "foot_" + bone[-1]
    return bone


class Model:
    def __init__(self, src):
        self.base, self.uv, self.faces, self.groups = obj(src / "3dobjs" / "base.obj")
        assert len(self.base) == 19158
        self.targets = src / "targets" / "macrodetails"
        path = src / "rigs" / "standard"
        rig = json.loads((path / "rig.game_engine.json").read_text())
        weights = json.loads((path / "weights.game_engine.json").read_text())["weights"]
        self.names = []

        def add(name):
            self.names.append(name)
            for child, r in rig.items():
                if r["parent"] == name and collapse(child) == child:
                    add(child)

        add("Root")
        self.parents = [
            self.names.index(rig[k]["parent"]) if k != "Root" else -1
            for k in self.names
        ]
        self.joints = [
            list(self.groups[rig[k]["head"]["cube_name"]]) for k in self.names
        ]
        # A small translation basis for eyelids, brow, cheeks and jaw. Each
        # shape is expressed relative to the skull and uses the same skinning
        # pass as the body, including lashes and brows on their helper cages.
        head = self.names.index("head")
        for label in ("lid_out", "lid_in", "brow", "cheek_l", "cheek_r", "jaw"):
            self.names.append(label)
            self.parents.append(head)
            self.joints.append(self.joints[head])
        self.weights = np.zeros((len(self.base), len(self.names)))
        for bone, links in weights.items():
            for vertex, w in links:
                self.weights[vertex, self.names.index(collapse(bone))] += w
        self.weights /= self.weights.sum(1, keepdims=True).clip(1e-8)
        folder = "../expression/units/caucasian/"

        def expression(tag):
            return self.morph(folder + tag)

        lids = expression("eye-left-closure") + expression("eye-right-closure")
        brows = expression("eyebrows-left-up") + expression("eyebrows-right-up")
        smile = expression("mouth-corner-puller")
        jaw = expression("mouth-open")
        w = (-lids[:, 1] / 0.18).clip(0, 0.94)
        d = (lids[:, 2] / 0.072).clip(-w, w)
        side = self.base[:, 0] > 0
        lift = (smile[:, 1] / 0.169).clip(0, 0.66)
        extra = np.stack(
            [
                (w + d) * 0.5,
                (w - d) * 0.5,
                (brows[:, 1] / 0.061).clip(0, 0.86),
                lift * side,
                lift * ~side,
                (-jaw[:, 1] / 0.47).clip(0, 0.68),
            ],
            axis=1,
        )
        extra /= np.maximum(1, extra.sum(1, keepdims=True))
        self.weights *= 1 - extra.sum(1, keepdims=True)
        self.weights[:, -6:] = extra

    @lru_cache(None)
    def morph(self, name):
        delta = np.zeros_like(self.base)
        with gzip.open(self.targets / (name + ".target.gz")) as stream:
            if not stream.peek(1):
                return delta
            target = np.loadtxt(stream, ndmin=2)
            delta[target[:, 0].astype(int)] = target[:, 1:]
        return delta

    def fit(self, gender, heritage, height, build, age):
        body = self.base.copy()
        # All figures use adult targets. Apply displacements to the helper cages
        # as well as the visible surface before fitting garments or finding joints.
        for year, scale in [("young", 1 - age), ("old", age)]:
            if not scale:
                continue
            for tag, mix in zip(("caucasian", "african", "asian"), heritage):
                if mix:
                    body += scale * mix * self.morph(f"{tag}-{gender}-{year}")
            for tone, ratio in [
                ("average", 1 - abs(build)),
                ("max" if build > 0 else "min", abs(build)),
            ]:
                if ratio:
                    body += (
                        scale
                        * ratio
                        * self.morph(
                            f"universal-{gender}-{year}-{tone}muscle-averageweight"
                        )
                    )
        skin = body[np.unique(self.faces[:, :, 0])]
        scale = height / np.ptp(skin[:, 1])
        origin = np.array([0, skin[:, 1].min(), 0])
        joints = np.stack([body[q].mean(0) for q in self.joints])
        joints[0] = origin
        return body, origin, scale, joints


@lru_cache(None)
def read_fitting(path):
    # hm08 supports direct vertex links and signed barycentric links with
    # additional displacement measured in three local body dimensions.
    refs, blend, delta, hide = [], [], [], set()
    scales = []
    mode = None
    for line in path.read_text(errors="replace").splitlines():
        s = line.split("#")[0].split()
        if not s:
            continue
        if s[0] in ("x_scale", "y_scale", "z_scale"):
            scales.append(("xyz".index(s[0][0]), int(s[1]), int(s[2]), float(s[3])))
        elif s[0] in ("verts", "delete_verts", "weights"):
            mode = s[0]
        elif not s[0].isdigit():
            continue
        elif mode == "verts":
            if len(s) == 1:
                refs.append([int(s[0])] * 3)
                blend.append([1, 0, 0])
                delta.append([0, 0, 0])
            else:
                assert len(s) in (6, 9), (path, s)
                refs.append(list(map(int, s[:3])))
                blend.append(list(map(float, s[3:6])))
                delta.append(list(map(float, s[6:])) if len(s) > 6 else [0, 0, 0])
        elif mode == "delete_verts":
            for lo, hi in re.findall(r"(\d+)(?:\s*-\s*(\d+))?", line):
                hide.update(range(int(lo), int(hi or lo) + 1))
    return scales, np.asarray(refs), np.asarray(blend), np.asarray(delta), sorted(hide)


@dataclass
class Part:
    xyz: np.ndarray
    uv: np.ndarray
    triangles: np.ndarray
    weights: np.ndarray

    def pack(self, origin, scale):
        points = (self.xyz - origin) * scale
        tri = self.triangles[:, :, 0]
        normal = np.zeros_like(points)
        a, b, c = points[tri].transpose(1, 0, 2)
        fn = np.cross(b - a, c - a)
        for j in tri.T:
            np.add.at(normal, j, fn)
        # Use native float attributes and four joint influences. Merge coincident
        # UV pairs, never vertices with distinct texture or deformation indices.
        pair, ids = np.unique(
            self.triangles.reshape(-1, 2), axis=0, return_inverse=True
        )
        v, uv = pair.T
        w = self.weights[v].clip(0)
        joints = np.argsort(-w, axis=1)[:, :4]
        weights = np.take_along_axis(w, joints, axis=1)
        assert weights.sum(1).min() > 0
        weights /= weights.sum(1, keepdims=True)
        joints[weights == 0] = 0
        result = np.zeros(
            len(v),
            dtype=[
                ("xyz", "<3f"),
                ("normal", "<3f"),
                ("uv", "<2f"),
                ("weights", "<4f"),
                ("bones", "<4H"),
            ],
        )
        result["xyz"] = points[v]
        result["normal"] = unit(normal[v])
        result["uv"] = self.uv[uv]
        result["weights"] = weights
        result["bones"] = joints
        assert result.dtype.itemsize == 56 and np.isfinite(points).all()
        return result, ids.ravel()


def garment(mh, body, asset, kind):
    objfile, clofile = asset
    raw, uv, triangles, _ = obj(objfile)
    scales, refs, blend, offset, hide = read_fitting(clofile)
    assert len(raw) == len(refs), (objfile, len(raw), len(refs))
    span = np.ones(3)
    for axis, a, b, d in scales:
        span[axis] = abs(body[a, axis] - body[b, axis]) / d
    xyz = np.einsum("ij,ijk->ik", blend, body[refs]) + offset * span
    weights = np.einsum("ij,ijk->ik", blend, mh.weights[refs]).clip(0)
    if kind in ("eye", "hair"):
        weights[:] = 0
        weights[:, mh.names.index("head")] = 1
    if kind == "hair":
        # Blend the lower lengths onto the back. A bowed head should not
        # lever a ponytail straight out behind the wearer.
        neck = body[mh.joints[mh.names.index("neck_01")], 1].mean()
        k = np.clip((neck + 0.62 - xyz[:, 1]) / 1.35, 0, 1)
        weights[:, mh.names.index("head")] = 1 - k
        weights[:, mh.names.index("spine_03")] = k
    if kind == "bridal":
        # A long train travels with the pelvis. Leg weights otherwise tear the
        # hem apart as the two feet move in opposite directions.
        mask = np.clip((-0.6 - xyz[:, 1]) / 2.2, 0, 1)
        weights *= 1 - mask[:, None]
        weights[:, mh.names.index("pelvis")] += mask
    if kind == "dress":
        # Share a fraction of the skirt motion between legs.
        mask = 0.46 * np.clip((-0.88 - xyz[:, 1]) / 1.65, 0, 1)
        weights *= 1 - mask[:, None]
        weights[:, mh.names.index("pelvis")] += mask
    return Part(xyz, uv, triangles, weights), hide
