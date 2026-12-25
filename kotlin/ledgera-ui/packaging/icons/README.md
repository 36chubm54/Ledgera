# Ledgera icon and splash

The icon is drawn by hand in VectorCraft; its exported files live outside the repository
(`assets/ic_launcher/` in the working copy: `ic_launcher.svg`, per-size Windows PNG/ICO, Android PNGs).
The files here are taken from that export. The export folder is git-ignored; the vector source
of the artwork is kept here as `ledgera-foreground.svg` (`assets/ic_launcher_foreground.svg`: the
cream serif L `#F6F3EB` and the gold coin `#D7B562`, no background; the icon puts it on the emerald
rounded square).

| File | Made from | Used by |
| --- | --- | --- |
| `ledgera.ico` | `windows/png/icon_{256,128,64,48,40,32,20,16}.png` packed into one ICO, 256 px frame first | Windows installers (msi, exe) |
| `ledgera.png` | `windows/png/icon_512.png` | Linux package (deb) |
| `src/desktopMain/resources/icons/ledgera-{16,20,32,40,48,64,128,256}.png` | `windows/png/icon_*.png` as drawn | window icon: Windows picks the size for title bar, taskbar, Alt+Tab |
| `src/commonMain/composeResources/drawable/app_icon.png` | `windows/png/icon_256.png` | in-app splash |
| `appResources/common/splash.png`, `splash@2x.png` | `node build-splash.js <1024 px icon> appResources/common` (Playwright, Inter Display font) | JVM splash shown while the app starts |

Pack the ICO with the script below. Each frame is stored as PNG, and the 256 px frame goes first:
Explorer's preview and the file's Properties show the first frame, so a small first frame shows up
blurred there. Pillow's `save(..., sizes=...)` writes the frames smallest first, so the directory is
written by hand:

```python
import io, struct
from PIL import Image
sizes = [256, 128, 64, 48, 40, 32, 20, 16]
frames = []
for s in sizes:
    buf = io.BytesIO()
    Image.open(f"windows/png/icon_{s}.png").convert("RGBA").save(buf, "PNG")
    frames.append(buf.getvalue())
offset = 6 + 16 * len(sizes)
entries = b""
for s, data in zip(sizes, frames):
    entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
with open("ledgera.ico", "wb") as f:
    f.write(struct.pack("<HHH", 0, 1, len(sizes)) + entries + b"".join(frames))
```
