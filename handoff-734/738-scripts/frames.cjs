// frames.cjs <out dir> <runtime dir> <frames,> <bundle.neko>... : plays each
// bundle on a made-up clock and saves the canvas at those frames.
const { chromium } = require('/opt/node-tools/node_modules/playwright');
const http=require('http'),fs=require('fs'),path=require('path');
const [out,rt,fr,...bundles]=process.argv.slice(2); const frames=fr.split(',').map(Number);
const KEYS=process.env.KEYS?JSON.parse(process.env.KEYS):[];  // [[frame,"down"|"up",code],...]
fs.mkdirSync(out,{recursive:true});
const types={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm'};
const srv=http.createServer((q,r)=>{let u=q.url.split('?')[0]; if(u==='/')u='/shell.html';
  const f=u.endsWith('.neko')?decodeURIComponent(u):path.join(rt,u); if(!fs.existsSync(f)){r.writeHead(404);return r.end()}
  r.writeHead(200,{'content-type':types[path.extname(f)]||'application/octet-stream'});fs.createReadStream(f).pipe(r)}).listen(0);
const init=()=>{ let now=1000; performance.now=()=>now; Date.now=()=>1.8e12+now;
  let seed=1; const rnd=()=>(seed=(seed*16807)%2147483647)/2147483647; Math.random=rnd;
  crypto.getRandomValues=a=>{const b=new Uint8Array(a.buffer,a.byteOffset,a.byteLength);for(let i=0;i<b.length;i++)b[i]=rnd()*256;return a};
  const real=requestAnimationFrame.bind(window); let q=[]; window.requestAnimationFrame=f=>q.push(f); window.__real=real;
  window.__step=()=>{const c=q;q=[];now+=1000/60;for(const f of c)f(now);return c.length}; };
(async()=>{
 const b=await chromium.launch({args:['--use-gl=angle','--use-angle=swiftshader','--enable-unsafe-swiftshader','--autoplay-policy=no-user-gesture-required']});
 let bad=0;
 const work=bundles.slice(); const run=async()=>{ for(let n;(n=work.shift());){ const name=path.basename(n,'.neko');
  const ctx=await b.newContext({viewport:{width:960,height:540}}); const p=await ctx.newPage(); const log=[];
  p.on('console',m=>log.push(m.text())); p.on('pageerror',e=>log.push('PAGEERROR '+e));
  await p.addInitScript(init); await p.addInitScript(`window.NEKOMATA_BUNDLE_URL=${JSON.stringify(n)}`);
  try { await p.goto(`http://127.0.0.1:${srv.address().port}/`);
  await p.waitForFunction(()=>!document.getElementById('start').disabled,null,{polling:100,timeout:60000});
  await p.evaluate(()=>document.getElementById('start').click()); await p.waitForTimeout(700);
  let at=0; for(const f of frames){
    while(at<f){ const ks=KEYS.filter(k=>k[0]===at); for(const k of ks){ if(k[1]==='down')await p.keyboard.down(k[2]); else await p.keyboard.up(k[2]); }
      const next=Math.min(f,...KEYS.map(k=>k[0]).filter(x=>x>at)); await p.evaluate(n=>{for(let i=0;i<n;i++)window.__step()},next-at); at=next; }
    const url=await p.evaluate(()=>{window.__step();return document.getElementById('canvas').toDataURL()}); at++;
    fs.writeFileSync(`${out}/${name}-${f}.png`,Buffer.from(url.split(',')[1],'base64')); }
  } catch(e){log.push('HARNESS '+e);bad++}
  fs.writeFileSync(`${out}/${name}.log`,log.join('\n')+'\n'); await ctx.close(); } };
 await Promise.all([run(),run()]); await b.close(); srv.close(); process.exitCode=bad?1:0; })();
