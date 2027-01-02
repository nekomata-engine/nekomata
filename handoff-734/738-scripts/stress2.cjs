const { chromium } = require('/opt/node-tools/node_modules/playwright');
const http=require('http'),fs=require('fs'),path=require('path');
const [rt,out,secs]=process.argv.slice(2);
const types={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm'};
const srv=http.createServer((q,r)=>{let u=q.url.split('?')[0]; if(u==='/')u='/shell.html';
  const f=u.endsWith('.neko')?u:path.join(rt,u); if(!fs.existsSync(f)){r.writeHead(404);return r.end()}
  r.writeHead(200,{'content-type':types[path.extname(f)]||'application/octet-stream'});fs.createReadStream(f).pipe(r)}).listen(0);
(async()=>{const b=await chromium.launch({args:['--use-gl=angle','--use-angle=swiftshader','--enable-unsafe-swiftshader','--autoplay-policy=no-user-gesture-required']});
const p=await (await b.newContext({viewport:{width:480,height:270}})).newPage();
await p.addInitScript(()=>{window.NEKOMATA_BUNDLE_URL='/tmp/w/b/stress_test.neko'});
p.on('console',m=>console.log(m.text()));
await p.goto(`http://127.0.0.1:${srv.address().port}/`);
await p.waitForFunction(()=>!document.getElementById('start').disabled);
await p.click('#start'); await p.waitForTimeout(2000); for(let i=0;i<4;i++){await p.keyboard.press('s',{delay:120});await p.waitForTimeout(150)} if(process.argv[5])await p.keyboard.press('d',{delay:120}); await p.waitForTimeout(200); await p.keyboard.press('j',{delay:120});
await p.waitForTimeout(secs*1000); await p.screenshot({path:out}); await b.close(); srv.close();})();
