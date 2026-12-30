"""Optional source cache for authoring a new cast. Never used by the game."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path, PurePosixPath
from tempfile import NamedTemporaryFile
from urllib.request import urlopen
from zipfile import ZipFile
from hashlib import sha256
from shutil import copyfileobj
import argparse
import json

MANIFEST = Path(__file__).with_name("sources.json")


def digest(path):
    sha = sha256()
    with path.open("rb") as f:
        for buf in iter(lambda: f.read(1024 * 512), b""):
            sha.update(buf)
    return sha.hexdigest()


def checked_file(root, local, source, offline):
    path = root / local
    if path.exists():
        if digest(path) != source["sha256"]:
            raise ValueError(f"Local source has changed, refusing to overwrite {path}")
        return path
    if offline:
        raise FileNotFoundError(path)
    if not source["url"].startswith("https://"):
        raise ValueError("Only HTTPS is supported")
    path.parent.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(dir=path.parent, delete=False) as f:
        temp = Path(f.name)
    try:
        with urlopen(source["url"], timeout=120) as stream, temp.open("wb") as target:
            copyfileobj(stream, target)
        if digest(temp) != source["sha256"]:
            raise ValueError(
                f"Upstream changed for {local}. Review the asset before updating sources.json"
            )
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)
    return path


def unpack(archive, dest, prefix=""):
    with ZipFile(archive) as z:
        for item in z.infolist():
            if item.is_dir() or not item.filename.startswith(prefix):
                continue
            path = PurePosixPath(item.filename[len(prefix) :])
            if path.is_absolute() or ".." in path.parts:
                raise ValueError(item.filename)
            out = dest / path
            if not out.resolve().is_relative_to(dest.resolve()):
                raise ValueError(item.filename)
            out.parent.mkdir(parents=True, exist_ok=True)
            with z.open(item) as f, out.open("wb") as w:
                copyfileobj(f, w)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("directory", type=Path)
    p.add_argument(
        "--offline",
        action="store_true",
        help="Recreate extracted data from verified archives already in cache",
    )
    p.add_argument(
        "--check",
        action="store_true",
        help="Verify local sources without downloads or extraction",
    )
    args = p.parse_args()
    sources = json.loads(MANIFEST.read_text())

    def obtain(name):
        return checked_file(
            args.directory, name, sources[name], args.offline or args.check
        )

    with ThreadPoolExecutor(max_workers=4) as pool:
        list(pool.map(obtain, sources))
    print(f"Verified {len(sources)} source files")
    if not args.check:
        rev = sources["mpfb.zip"]["url"].split("/")[-1]
        unpack(
            args.directory / "mpfb.zip",
            args.directory / "mh",
            f"mpfb2-{rev}/src/mpfb/data/",
        )
        unpack(args.directory / "system.zip", args.directory / "system")


if __name__ == "__main__":
    main()
