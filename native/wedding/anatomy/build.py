"""Compile a wardrobe of fully dressed, articulated people. No model imports at game time."""

from pathlib import Path
import argparse
import json
from functools import lru_cache
import numpy as np
from PIL import Image
from fit import Model, Part, garment

# Height in metres, adult MakeHuman target blend, build and age, cut, hair, eye colour.
# Entry order only matters for named roles. The remaining performers are shared by crowds.
CAST = [
    (1.70, [0.54, 0.13, 0.33], 0.05, 0.02, 1855, "3542", "green"),
    (1.83, [0.82, 0.10, 0.08], 0.48, 0.08, 1746, "short02", "brown"),
    (1.66, [0.14, 0.78, 0.08], 0.09, 0.01, 1739, "afro01", "brown"),
    (1.79, [0.28, 0.12, 0.60], 0.06, 0.12, 1733, "short04", "brown"),
    (1.73, [0.79, 0.06, 0.15], -0.12, 0.02, 1730, "long01", "blue"),
    (1.87, [0.06, 0.88, 0.06], 0.51, 0.04, 1317, "short01", "brown"),
    (1.69, [0.20, 0.08, 0.72], 0.06, 0.36, 1613, "bob01", "brown"),
    (1.77, [0.57, 0.39, 0.04], 0.14, 0.29, 1740, "short01", "brown"),
    (1.64, [0.34, 0.18, 0.48], 0.11, 0.07, 1854, "ponytail01", "brown"),
    (1.88, [0.80, 0.06, 0.14], 0.69, 0.51, 1740, "short04", "blue"),
    (1.77, [0.12, 0.82, 0.06], 0.2, 0.11, 1730, "braid01", "brown"),
    (1.82, [0.12, 0.12, 0.76], 0.13, 0.07, 1317, "short01", "brown"),
    (1.73, [0.76, 0.09, 0.15], 0.12, 0.04, 1613, "bob02", "grey"),
    (1.75, [0.11, 0.75, 0.14], 0.36, 0.31, 1733, "short02", "brown"),
    (1.67, [0.75, 0.18, 0.07], -0.05, 0.48, 1854, "3542", "blue"),
    (1.81, [0.73, 0.15, 0.12], 0.28, 0.06, 1317, "short04", "green"),
]


def inputs(src, name):
    if name.isdigit():
        path = src / "library" / name
        return (path / "obj", path / "mhclo")
    path = src / "system" / name
    return (next(path.glob("*.obj")), next(path.glob("*.mhclo")))


@lru_cache(None)
def texture(src, out, key, limit, alpha=False):
    folder = src / "system" / key
    if key.split("/")[0].isdigit():
        path = src / "library" / key
    elif key.endswith(".png"):
        path = folder
    else:
        props = next(folder.glob("*.mhmat")).read_text().splitlines()
        path = folder / next(
            s.split()[-1] for s in props if s.startswith("diffuseTexture ")
        )
    label = key.replace("/", "-").removesuffix(".png")
    filename = label + (".png" if alpha else ".jpg")
    image = Image.open(path).convert("RGBA" if alpha else "RGB")
    image.thumbnail((limit, limit), Image.Resampling.LANCZOS)
    image.info.clear()
    if alpha:
        image.save(out / filename)
    else:
        image.save(out / filename, quality=94, subsampling=0)
    return filename


def fit_actor(src, dest, mh, number, profile):
    height, mix, build, age, suit, hair, eyes = profile
    femme = number % 2 == 0
    gender = "female" if femme else "male"
    skin = ("caucasian", "african", "asian")[np.argmax(mix)]
    label = "middleage" if age > 0.25 else "young"
    full = label + "_" + skin + "_" + gender
    body, origin, scale, joints = mh.fit(gender, mix, height, build, age)
    body += mh.morph("../mouth/mouth-angles-up") * (
        0.19 if number in (0, 1, 4) else 0.09
    )
    body += (
        mh.morph("../head/head-" + ["oval", "square", "round", "diamond"][number % 4])
        * 0.18
    )
    hide = np.zeros(len(body), dtype=bool)
    parts = []

    def fit(kind, key, diffuse, size=1024, normal=None, alpha=False):
        part, masked = garment(mh, body, inputs(src, key), kind)
        hide[masked] = True
        parts.append(
            (
                part,
                dict(
                    kind=kind,
                    albedo=texture(src, dest, diffuse, size, alpha) if diffuse else "",
                    normal=texture(src, dest, normal, 1024) if normal else None,
                ),
            )
        )

    skirt = suit in (1855, 1730, 1854, 1613)
    kind = "bridal" if suit == 1855 else "dress" if skirt else "suit"
    fit(
        kind,
        str(suit),
        None if suit == 1855 else f"{suit}/diffuse",
        2048 if suit == 1746 else 1024,
        f"{suit}/normals" if suit in [1739, 1746, 1740, 1733] else None,
    )
    shoe = "1734" if femme else "1732"
    fit("shoe", shoe, shoe + "/diffuse", 512, shoe + "/normals")
    ground = min(parts[1][0].xyz[:, 1].min(), origin[1])
    origin[1] = ground
    joints[0] = origin
    fit("eye", "eyes/low-poly", f"eyes/materials/{eyes}_eye.png", 256)
    # Some of the set are plucked so thin that they look drawn on.
    brow = {3: 12, 6: 1, 11: 2}.get(number, 1 + number * 7 % 12)
    brow = f"eyebrows/eyebrow{brow:03d}"
    fit("brow", brow, brow, 256, alpha=True)
    lashes = "eyelashes/eyelashes0" + ("2" if femme else "1")
    fit("lash", lashes, lashes, 256, alpha=True)
    hkey = hair if hair.isdigit() else "hair/" + hair
    fit("hair", hkey, hair + "/diffuse" if hair.isdigit() else hkey, 1024, alpha=True)

    # Omit geometry hidden by the artist's wardrobe masks. Keep wrist/collar borders.
    tri = mh.faces[~hide[mh.faces[:, :, 0]].all(1)]
    parts.insert(
        0,
        (
            Part(body, mh.uv, tri, mh.weights),
            dict(
                kind="skin",
                albedo=texture(src, dest, "skins/" + full, 2048),
                normal=None,
            ),
        ),
    )
    info = []
    vertices = []
    elements = []
    total = 0
    for obj, material in parts:
        v, i = obj.pack(origin, scale)
        vertices.append(v)
        elements.append((i + total).astype("<u2"))
        info.append(dict(material, indices=len(i)))
        total += len(v)
    assert total < 65536, (number, total)
    filename = f"actor{number:02}.mesh"
    (dest / filename).write_bytes(
        np.concatenate(vertices).tobytes() + np.concatenate(elements).tobytes()
    )
    print(
        f"{filename}  {total:5d} vertices, {sum(map(len, elements)) // 3:5d} triangles",
        flush=True,
    )
    return dict(
        file=filename,
        vertices=total,
        parts=info,
        height=height,
        joints=((joints - origin) * scale).round(7).tolist(),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument(
        "--output", type=Path, default=Path(__file__).with_name("Wardrobe")
    )
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True)
    mh = Model(args.source / "mh")
    actors = [fit_actor(args.source, args.output, mh, i, p) for i, p in enumerate(CAST)]
    (args.output / "index.json").write_text(
        json.dumps(
            dict(version=1, names=mh.names, parents=mh.parents, actors=actors),
            separators=(",", ":"),
        )
        + "\n"
    )
    from motion import bake_motion

    bake_motion(args.source, args.output)


if __name__ == "__main__":
    main()
