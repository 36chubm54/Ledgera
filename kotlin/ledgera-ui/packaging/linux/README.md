# The card in Linux software centres

`packageDeb` unpacks the package jpackage made, and `software_card.py` adds to it:

| In the package | From |
| --- | --- |
| `/usr/share/metainfo/io.github._36chubm54.Ledgera.metainfo.xml` | `ledgera.metainfo.xml` and the notes in `docs/releases/<version>.json` |
| `/usr/share/applications/io.github._36chubm54.Ledgera.desktop` | `ledgera.desktop` |
| `/usr/share/icons/hicolor/*/apps/io.github._36chubm54.Ledgera.png` | the app's icons |

- **The id stays for good**, also for Flatpak and other formats and for the stable version. The
  underscore is there because a part of an id must not start with a digit.
- `StartupWMClass` is the window class Java makes from the main class, `app.ledgera.MainKt`.
- The release entry has the version of the package (`3.0.N`): GNOME Software shows the notes only
  if the two are equal. The version people know is the first line of the notes.
- Before the installation (a double click on the `.deb`) software centres show only the package's
  own description, which is in `software_card.py`; screenshots appear once the app is installed.

**Screenshots** are 1600x900, without the window frame, with fictional data. The addresses are pinned
to the commit that added the pictures, because installed packages keep them: commit new pictures
first, then put that commit into `ledgera.metainfo.xml`. The commit has to stay on GitHub, so do not
squash or rebase it away.

## The .rpm and the AppImage

`other_packages.py` makes both from the finished `.deb`, so every Linux package holds
the same program and card. In CI they have a job of their own, which does not wait for Windows.

- **Neither has the update helper**, which installs `.deb` files only: the app then says that it is
  updated by hand. With the helper an AppImage would take itself for the `.deb` where both are present.
- `.rpm` (`ledgera.spec`, needs `rpmbuild`): rpm finds the needed system libraries itself. The keyring
  tool is required by path, because its package has different names in Fedora and openSUSE. It is not
  signed yet: `sudo dnf install ./<file>.rpm` takes it with a warning, `zypper` asks first
  (`--allow-unsigned-rpm`), and plain `rpm -i` refuses it from Fedora 45 on.
- AppImage (needs `mksquashfs`): the runtime of
  [type2-runtime](https://github.com/AppImage/type2-runtime) followed by a squashfs image. The runtime is
  the script's last argument; CI downloads a fixed version and checks its SHA-256.
  Nothing installs `secret-tool` for an AppImage: without it the keys last until the app closes.
- CI starts both (`tools/linux-packages/try-start.sh`): the `.rpm` in Fedora and openSUSE containers.

Check a package: `appstreamcli validate <metainfo>` and `desktop-file-validate <desktop>`;
CI does it on the installed package (`linux-software-card` in `kotlin-installers.yml`).
