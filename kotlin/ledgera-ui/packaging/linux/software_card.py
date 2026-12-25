#!/usr/bin/env python3
"""Adds the software-centre card to an unpacked jpackage .deb.

Usage: software_card.py <unpacked package> <version shown to people>

jpackage writes the menu entry from a script after the installation, so it belongs to no package:
software centres then cannot tell which package the app is, and show no card. Here the menu entry,
its icons and the AppStream file become files of the package, and the script lines go away.
"""

import json
import os
import re
import shutil
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
MODULE = HERE.parents[1]
APP_ID = "io.github._36chubm54.Ledgera"
RELEASES = HERE.parents[3] / "docs" / "releases"
LANG = "{http://www.w3.org/XML/1998/namespace}lang"

# What a software centre shows for a .deb file that is not installed yet.
DESCRIPTION = """\
Description: Track wallets, budgets and debts in several currencies
 Ledgera keeps your personal finances on your own computer: wallets, income
 and expenses, budgets, debts, assets and goals, regular payments, analytics
 and reports. No account is needed.
 .
 This is a beta version: keep a backup of your data.
Homepage: https://github.com/36chubm54/Ledgera
"""


def add_release(component: ET.Element, package_version: str, version: str) -> None:
    """The entry of this version, with the notes the updater shows for it, if it has any.

    GNOME Software shows the notes only if the entry has the version of the package (3.0.N), so the
    version people know goes to the text.
    """
    built = int(os.environ.get("SOURCE_DATE_EPOCH") or time.time())
    releases = component.find("releases")
    if releases is None:
        raise SystemExit("metainfo: no <releases>")
    release = ET.SubElement(
        releases,
        "release",
        version=package_version,
        type="development" if "-" in version else "stable",
        date=time.strftime("%Y-%m-%d", time.gmtime(built)),
    )
    description = ET.SubElement(release, "description")
    ET.SubElement(description, "p").text = f"Ledgera {version}"
    notes_file = RELEASES / f"{version}.json"
    if not notes_file.is_file():
        return
    notes = json.loads(notes_file.read_text(encoding="utf-8"))["notes"]
    items = ET.SubElement(description, "ul")
    for number, text in enumerate(notes["en"]):
        ET.SubElement(items, "li").text = text
        for language in ("ru", "kk"):
            if number < len(notes.get(language, [])):
                ET.SubElement(items, "li", {LANG: language}).text = notes[language][number]


def install(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)


def drop_menu_script(package: Path) -> None:
    """Takes out the menu entry that jpackage's scripts add and remove."""
    for name in ("postinst", "prerm"):
        script = package / "DEBIAN" / name
        text, count = re.subn(r"^xdg-desktop-menu .*\n", "", script.read_text(), flags=re.MULTILINE)
        if count != 1:
            raise SystemExit(f"{name}: expected one xdg-desktop-menu line, found {count}")
        script.write_text(text)
    (entry,) = package.glob("opt/*/lib/*.desktop")
    entry.unlink()


def describe(package: Path) -> str:
    """Replaces the description of the package and returns its version."""
    control = package / "DEBIAN" / "control"
    text, count = re.subn(
        r"^Description:.*\n(?: .*\n)*", DESCRIPTION, control.read_text(), flags=re.MULTILINE
    )
    if count != 1:
        raise SystemExit("control: no description to replace")
    control.write_text(text)
    version = re.search(r"^Version: (.+)$", text, flags=re.MULTILINE)
    if version is None:
        raise SystemExit("control: no version")
    return version[1]


def main(package: Path, version: str) -> None:
    drop_menu_script(package)
    package_version = describe(package)

    share = package / "usr" / "share"
    install(HERE / "ledgera.desktop", share / "applications" / f"{APP_ID}.desktop")
    icons = {
        size: MODULE / f"src/desktopMain/resources/icons/ledgera-{size}.png"
        for size in (16, 32, 48, 64, 128, 256)
    }
    icons[512] = MODULE / "packaging/icons/ledgera.png"
    for size, icon in icons.items():
        install(icon, share / f"icons/hicolor/{size}x{size}/apps/{APP_ID}.png")

    tree = ET.parse(HERE / "ledgera.metainfo.xml")
    add_release(tree.getroot(), package_version, version)
    ET.indent(tree)
    metainfo = share / "metainfo" / f"{APP_ID}.metainfo.xml"
    metainfo.parent.mkdir(parents=True, exist_ok=True)
    tree.write(metainfo, encoding="UTF-8", xml_declaration=True)

    # Whatever umask the build has, everyone must be able to read these.
    for path in [package / "usr", *(package / "usr").rglob("*")]:
        path.chmod(0o755 if path.is_dir() else 0o644)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    main(Path(sys.argv[1]), sys.argv[2])
