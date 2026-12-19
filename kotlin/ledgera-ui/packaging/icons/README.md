# Ledgera icon and splash

`ledgera.svg` is the source of every icon and splash image of the Kotlin UI. The other files are
rendered from it; regenerate them after changing the SVG:

```bash
mkdir -p /tmp/ledgera-assets
node kotlin/ledgera-ui/packaging/icons/build-assets.js \
  kotlin/ledgera-ui/packaging/icons/ledgera.svg /tmp/ledgera-assets   # needs Playwright + Chromium, Inter Display font
python kotlin/ledgera-ui/packaging/icons/build-ico.py /tmp/ledgera-assets   # needs Pillow
```

Then copy:

| Rendered file | Goes to | Used by |
| --- | --- | --- |
| `ledgera.ico` | `packaging/icons/ledgera.ico` | Windows installers (msi, exe) |
| `icon-512.png` | `packaging/icons/ledgera.png` | Linux package (deb) |
| `icon-256.png` | `src/commonMain/composeResources/drawable/app_icon.png` | window and taskbar icon, in-app splash |
| `splash.png`, `splash@2x.png` | `appResources/common/` | JVM splash shown while the app starts |
