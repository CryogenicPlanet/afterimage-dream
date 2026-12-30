"""Distil motion tracks from the Avatar Studio Rocketbox GLBs into the shared rig.
No character meshes, materials, sound or textures are taken from these files.
"""

from pathlib import Path
import json, struct
import numpy as np
from scipy.spatial.transform import Rotation


class ClipLibrary:
    def __init__(self, source):
        b = source.read_bytes()
        i = 20 + struct.unpack_from("<I", b, 12)[0]
        self.j = json.loads(b[20:i])
        self.data = b[i + 8 :]
        self.nodes = self.j["nodes"]
        self.named = {n["name"].split(":")[-1]: i for i, n in enumerate(self.nodes)}

    def read(self, i):
        info = self.j["accessors"][i]
        view = self.j["bufferViews"][info["bufferView"]]
        assert info["componentType"] == 5126 and "byteStride" not in view
        d = {"VEC4": 4, "VEC3": 3, "SCALAR": 1}[info["type"]]
        return np.frombuffer(
            self.data,
            dtype="<f",
            count=info["count"] * d,
            offset=view.get("byteOffset", 0) + info.get("byteOffset", 0),
        ).reshape(-1, d)

    def frames(self, name):
        keys = {}
        t = [0]
        if name:
            track = next(a for a in self.j["animations"] if a["name"] == name)
            for c in track["channels"]:
                target = c["target"]
                channel = track["samplers"][c["sampler"]]
                u = self.read(channel["input"])[:, 0]
                keys[target["node"], target["path"]] = (u, self.read(channel["output"]))
                if len(u) > len(t):
                    t = u
        p, q = {}, {}

        def visit(i, parent, rot):
            node = self.nodes[i]

            def get(k, default):
                if (i, k) in keys:
                    u, v = keys[i, k]
                    if len(t) == len(u) and np.allclose(t, u):
                        return v
                    if k == "rotation" and len(u) > 1:
                        from scipy.spatial.transform import Slerp

                        return Slerp(u, Rotation.from_quat(v))(
                            t.clip(u[0], u[-1])
                        ).as_quat()
                    return np.array([np.interp(t, u, c) for c in v.T]).T
                return np.tile(node.get(k, default), (len(t), 1))

            xyz = parent + rot.apply(get("translation", [0, 0, 0]))
            r = rot * Rotation.from_quat(get("rotation", [0, 0, 0, 1]))
            key = node["name"].split(":")[-1]
            p[key] = xyz
            q[key] = r
            for child in node.get("children", []):
                visit(child, xyz, r)

        visit(self.named["Rig"], np.zeros(3), Rotation.identity())
        return np.asarray(t), p, q


# Reorient the clip into hm08 joint frames once. Preserve the target body's rest
# lengths, and discard the source root travel. Locomotion speed comes from nav.
NAMES = {
    "pelvis": "Hips",
    "spine_01": "Spine",
    "spine_02": "Spine1",
    "spine_03": "Spine2",
    "neck_01": "Neck",
    "head": "Head",
}
for suffix, side in [("l", "Left"), ("r", "Right")]:
    for k, v in [
        ("clavicle", "Shoulder"),
        ("upperarm", "Arm"),
        ("lowerarm", "ForeArm"),
        ("hand", "Hand"),
        ("thigh", "UpLeg"),
        ("calf", "Leg"),
        ("foot", "Foot"),
        ("middle_01", "HandMiddle1"),
    ]:
        NAMES[k + "_" + suffix] = side + v


def swing(a, b):
    x = a / np.linalg.norm(a)
    y = b / np.linalg.norm(b)
    q = np.r_[np.cross(x, y), 1 + np.dot(x, y)]
    return Rotation.from_quat(q / np.linalg.norm(q))


def convert(source, rig, reference):
    lib = ClipLibrary(source)
    _, neutral, rest = lib.frames(None)
    order = [k for k in rig["names"] if k in NAMES and not k.startswith("middle_")]
    base = {k: np.array(p) for k, p in zip(rig["names"], reference["joints"])}
    offset = {}
    for k in order:
        target = NAMES[k]
        adjust = Rotation.identity()
        if k.startswith(("upperarm", "lowerarm", "hand", "thigh", "calf")):
            child = rig["names"][rig["names"].index(k) + 1]
            adjust = swing(
                base[child] - base[k], neutral[NAMES[child]][0] - neutral[target][0]
            )
        offset[k] = rest[target].inv() * adjust
    for name in ["Idle", "Walk", "Talk", "Laugh", "Clap"]:
        t, p, q = lib.frames(name)
        active = {}
        frame = np.zeros((len(t), len(order) + 1, 4))
        for i, k in enumerate(order):
            parent = rig["names"][rig["parents"][rig["names"].index(k)]]
            active[k] = q[NAMES[k]] * offset[k]
            local = active[parent].inv() * active[k] if parent in active else active[k]
            frame[:, i, :] = local.as_quat()
        hips = p["Hips"]
        root = hips - hips[0] - (hips[-1] - hips[0]) * (t / t[-1])[:, None]
        frame[:, -1, :3] = root
        frame[:, -1, 3] = 0
        assert np.isfinite(frame).all()
        yield (
            dict(
                name=name,
                seconds=float(t[-1]),
                frames=len(t),
                travel=float(abs(hips[0, 2] - hips[-1, 2])),
                bones=order,
            ),
            frame.astype("<f"),
        )


def bake_motion(src, dest):
    layout = json.loads((dest / "index.json").read_text())
    meta = []
    with (dest / "movement.bin").open("wb") as out:
        for i, person in enumerate(["sophia", "daniel"]):
            group = []
            for info, frames in convert(
                src / "motion" / (person + "_formal.glb"), layout, layout["actors"][i]
            ):
                info["offset"] = out.tell() // 16
                out.write(frames.tobytes())
                group.append(info)
            meta.append(group)
    (dest / "movement.json").write_text(json.dumps(meta, separators=(",", ":")) + "\n")
    for doc in ["LICENSE", "THIRD_PARTY_NOTICES.md"]:
        (dest / ("AvatarStudio-" + doc)).write_bytes(
            (src / "motion" / doc).read_bytes()
        )


if __name__ == "__main__":
    import sys

    bake_motion(Path(sys.argv[1]), Path(__file__).with_name("Wardrobe"))
