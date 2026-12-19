// Renders the Ledgera icon PNGs and the startup splash from the icon SVG. See README.md.
// usage: node build_assets.js <icon.svg> <outdir>
const {chromium}=require('playwright');const fs=require('fs');
(async()=>{const [svgPath,out]=process.argv.slice(2);const svg=fs.readFileSync(svgPath,'utf8');
const b=await chromium.launch();
for(const sz of [16,20,24,32,40,48,64,128,256,512]){const p=await b.newPage({viewport:{width:sz,height:sz}});
await p.setContent(`<html><body style="margin:0;background:transparent">${svg.replace('width="512" height="512"',`width="${sz}" height="${sz}" style="display:block"`)}</body></html>`);
await p.screenshot({path:`${out}/icon-${sz}.png`,omitBackground:true});await p.close();}
const uri='data:image/svg+xml;base64,'+Buffer.from(svg).toString('base64');
for(const sc of [1,2]){const p=await b.newPage({viewport:{width:480,height:280},deviceScaleFactor:sc});
await p.setContent(`<html><body style="margin:0"><div id="s" style="box-sizing:border-box;border:1px solid #CFC7B8;width:480px;height:280px;background:linear-gradient(160deg,#FFFCF6,#ECE5D8);display:flex;align-items:center;justify-content:center;gap:24px;font-family:'Inter Display'">
<img src="${uri}" width="112" height="112">
<div><div style="font-size:50px;font-weight:600;letter-spacing:-1px;line-height:1;color:#1F4A42">Ledgera</div>
<div style="font-size:15px;font-weight:500;color:#9C6A2F;margin-top:10px;letter-spacing:.3px">Version 3.0 beta</div></div></div></body></html>`);
await p.waitForTimeout(200);await (await p.$('#s')).screenshot({path:`${out}/splash${sc==2?'@2x':''}.png`});await p.close();}
await b.close()})()
