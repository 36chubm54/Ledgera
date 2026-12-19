// Renders the JVM startup splash (splash.png and splash@2x.png) around the app icon. See README.md.
// usage: node build-splash.js <icon.png, 1024 px> <out dir>
const { chromium } = require('playwright');
const fs = require('fs');

(async () => {
  const [iconPath, out] = process.argv.slice(2);
  const icon = 'data:image/png;base64,' + fs.readFileSync(iconPath).toString('base64');
  const browser = await chromium.launch();
  for (const scale of [1, 2]) {
    const page = await browser.newPage({ viewport: { width: 480, height: 280 }, deviceScaleFactor: scale });
    await page.setContent(`<html><body style="margin:0">
<div id="s" style="box-sizing:border-box;border:1px solid #CFC7B8;width:480px;height:280px;
  background:linear-gradient(160deg,#FFFCF6,#ECE5D8);display:flex;align-items:center;justify-content:center;gap:24px;
  font-family:'Inter Display'">
  <img src="${icon}" width="112" height="112">
  <div>
    <div style="font-size:50px;font-weight:600;letter-spacing:-1px;line-height:1;color:#1F4A42">Ledgera</div>
    <div style="font-size:15px;font-weight:500;color:#9C6A2F;margin-top:10px;letter-spacing:.3px">Version 3.0 beta</div>
  </div>
</div></body></html>`);
    await page.waitForTimeout(200);
    await (await page.$('#s')).screenshot({ path: `${out}/splash${scale === 2 ? '@2x' : ''}.png` });
    await page.close();
  }
  await browser.close();
})();
