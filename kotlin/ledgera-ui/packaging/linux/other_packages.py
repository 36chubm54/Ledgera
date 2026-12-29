#!/usr/bin/env python3
"""Makes an .rpm or an .AppImage with the program and the software-centre card of the finished .deb.

Usage: other_packages.py <the .deb> <new file.rpm>
       other_packages.py <the .deb> <new file.AppImage> <AppImage runtime>

Needs dpkg-deb, and rpmbuild for the .rpm or mksquashfs for the .AppImage.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
APP_ID = "io.github._36chubm54.Ledgera"
PROGRAM = Path("opt/ledgera-beta")


def unpack(deb: Path, tree: Path) -> str:
    """Unpacks the .deb without its update helper and returns the version of the package."""
    subprocess.run(["dpkg-deb", "--extract", deb, tree], check=True)
    # The helper installs .deb files only. Without it the app says that it is updated by hand; with
    # it an AppImage would take itself for the .deb wherever that one is installed as well.
    (tree / PROGRAM / "lib/app/resources/ledgera-update-helper").unlink()
    shutil.rmtree(tree / "usr/share/doc", ignore_errors=True)
    field = ["dpkg-deb", "--field", deb, "Version"]
    return subprocess.run(field, check=True, capture_output=True, text=True).stdout.strip()


def make_rpm(tree: Path, version: str, target: Path, work: Path) -> None:
    # rpm finds the libraries the program needs by itself; those it brings along are not to be
    # looked for in the distribution.
    own = sorted({re.escape(file.name) for file in tree.rglob("*.so*")})
    macros = {
        "_topdir": work / "rpm",
        "app_version": version,
        "app_tree": tree,
        "app_id": APP_ID,
        "__requires_exclude": f"^({'|'.join(own)})(\\\\(|$)",
    }
    defines = [part for name, value in macros.items() for part in ("--define", f"{name} {value}")]
    spec = HERE / "ledgera.spec"
    subprocess.run(["rpmbuild", "-bb", "--target", "x86_64", *defines, spec], check=True)
    (made,) = (work / "rpm/RPMS").rglob("*.rpm")
    shutil.move(made, target)


def make_appimage(tree: Path, target: Path, runtime: Path) -> None:
    share = tree / "usr/share"
    entry = share / f"applications/{APP_ID}.desktop"
    text, count = re.subn(r"^Exec=.*$", "Exec=LedgeraBeta", entry.read_text("utf-8"), flags=re.M)
    if count != 1:
        raise SystemExit(f"{entry.name}: expected one Exec line, found {count}")
    entry.write_text(text, encoding="utf-8")

    # What the runtime starts, and what desktops read from the file: menu entry and icon.
    (tree / "AppRun").symlink_to(PROGRAM / "bin/LedgeraBeta")
    (tree / entry.name).symlink_to(entry.relative_to(tree))
    icon = Path(f"usr/share/icons/hicolor/256x256/apps/{APP_ID}.png")
    shutil.copyfile(tree / icon, tree / f"{APP_ID}.png")
    (tree / ".DirIcon").symlink_to(f"{APP_ID}.png")

    # An AppImage is the runtime followed by a squashfs image.
    image = target.with_suffix(".squashfs")
    image.unlink(missing_ok=True)
    options = ["-all-root", "-noappend", "-no-progress", "-comp", "zstd", "-b", "128K"]
    subprocess.run(["mksquashfs", tree, image, *options], check=True, stdout=subprocess.DEVNULL)
    with target.open("wb") as whole:
        for part in (runtime, image):
            with part.open("rb") as source:
                shutil.copyfileobj(source, whole)
    image.unlink()
    target.chmod(0o755)


def main(deb: Path, target: Path, runtime: Path | None) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        tree = work / "tree"
        version = unpack(deb, tree)
        # mkdtemp's folder is private, and the image takes the mode of its root from the tree.
        os.chmod(tree, 0o755)
        if runtime is None:
            make_rpm(tree, version, target, work)
        else:
            make_appimage(tree, target, runtime)


if __name__ == "__main__":
    paths = [Path(argument).resolve() for argument in sys.argv[1:]]
    kinds = {2: ".rpm", 3: ".AppImage"}
    if len(paths) not in kinds or paths[1].suffix != kinds[len(paths)]:
        raise SystemExit(__doc__)
    main(paths[0], paths[1], paths[2] if len(paths) == 3 else None)
