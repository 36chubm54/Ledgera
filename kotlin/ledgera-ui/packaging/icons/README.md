# Ledgera icon and splash

The icon is drawn by hand in VectorCraft; its exported files live outside the repository
(`assets/ic_launcher/` in the working copy: `ic_launcher.svg`, per-size Windows PNG/ICO, Android PNGs).
The files here are taken from that export. The export folder is git-ignored; the vector source
of the artwork is kept here as `ledgera-foreground.svg` (`assets/ic_launcher_foreground.svg`: the
cream serif L `#F6F3EB` and the gold coin `#D7B562`, no background; the icon puts it on the emerald
rounded square).

| File | Made from | Used by |
| --- | --- | --- |
| `ledgera.ico` | `windows/png/icon_{16,20,32,40,48,64,128,256}.png` packed into one ICO (Pillow) | Windows installers (msi, exe) |
| `ledgera.png` | `android/mdpi/icon.png` (1024 px) scaled to 512 px | Linux package (deb) |
| `src/desktopMain/resources/icons/ledgera-{16,20,32,40,48,64,128,256}.png` | `windows/png/icon_*.png` as drawn | window icon: Windows picks the size for title bar, taskbar, Alt+Tab |
| `src/commonMain/composeResources/drawable/app_icon.png` | `windows/png/icon_256.png` | in-app splash |
| `appResources/common/splash.png`, `splash@2x.png` | `node build-splash.js <1024 px icon> appResources/common` (Playwright, Inter Display font) | JVM splash shown while the app starts |

Pack the ICO with:

```python
from PIL import Image
sizes = [16, 20, 32, 40, 48, 64, 128, 256]
images = [Image.open(f"windows/png/icon_{s}.png").convert("RGBA") for s in sizes]
images[-1].save("ledgera.ico", sizes=[i.size for i in images], append_images=images[:-1])
```
