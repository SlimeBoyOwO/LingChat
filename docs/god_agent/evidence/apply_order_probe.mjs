import { spawn } from 'node:child_process';
import { writeFile, mkdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
const CHROME='C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';
const PORT=9530; const OUT='D:\\tmp\\shots';
await mkdir(OUT,{recursive:true}); await mkdir(join('D:\\tmp','cp'+PORT),{recursive:true});
const MOCK = await readFile('D:\\tmp\\mock_tauri.js','utf8');
const EVMOCK = await readFile('D:\\tmp\\mock_events.js','utf8');
const chrome=spawn(CHROME,['--headless=new','--no-sandbox','--disable-breakpad','--no-first-run','--no-default-browser-check','--hide-scrollbars','--force-device-scale-factor=1','--enable-unsafe-swiftshader','--ignore-gpu-blocklist','--remote-debugging-port='+PORT,'--user-data-dir='+join('D:\\tmp','cp'+PORT),'--window-size=1440,960','about:blank'],{stdio:'ignore'});
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function wsUrl(){for(let i=0;i<100;i++){try{const l=await(await fetch('http://127.0.0.1:'+PORT+'/json/list')).json();const p=l.find(t=>t.type==='page');if(p)return p.webSocketDebuggerUrl;}catch{}await sleep(200);}throw new Error('x');}
const ws=new WebSocket(await wsUrl()); await new Promise((res,rej)=>{ws.onopen=res;ws.onerror=rej;});
let id=0;const pend=new Map();
ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.id&&pend.has(m.id)){pend.get(m.id)(m);pend.delete(m.id);}};
const send=(m,p={})=>new Promise(r=>{const i=++id;pend.set(i,r);ws.send(JSON.stringify({id:i,method:m,params:p}));});
await send('Page.enable');await send('Runtime.enable');
await send('Page.addScriptToEvaluateOnNewDocument',{source:MOCK});
await send('Page.addScriptToEvaluateOnNewDocument',{source:EVMOCK});
await send('Page.navigate',{url:'http://localhost:1420/chat'});
await sleep(14000);
const ev=async e=>{const r=await send('Runtime.evaluate',{expression:e,awaitPromise:true,returnByValue:true});return r.result?.result?.value??('ERR:'+(r.result?.exceptionDetails?.exception?.description||''));};

// A4：按草案顺序投放 8 条事件，逐条记录队列消费顺序
const res = await ev(`(async()=>{
  const H = window.__TAURI_EVENT_HANDLERS__;
  const fire = (name, payload) => {
    const h = H.get(name); if(!h) return false;
    const fn = window['_'+h];
    if(typeof fn==='function') fn({ event:name, payload, id:0 });
    return true;
  };
  const seen = [];
  const app = document.querySelector('#app')?.__vue_app__;
  const pinia = app?.config.globalProperties.$pinia;
  const game = pinia?.state.value.game;
  const ui = pinia?.state.value.ui;

  // 按草案顺序（与截图里那 8 条一致）
  const seq = [
    ['script:narration', { text:'雨点砸在遮阳棚上', duration:0 }],
    ['script:background', { imagePath:'', transition:0.5, duration:0 }],
    ['script:music', { musicPath:'', duration:0 }],
    ['script:ambient', { ambientPath:'', duration:0 }],
    ['script:present-pic', { imagePath:'', scale:1, duration:0 }],
    ['script:background-effect', { effect:'rain', duration:0 }],
    ['script:sound', { soundPath:'', duration:0 }],
    ['script:player', { text:'这雨下得真大。', duration:0 }],
  ];
  for(const [n,p] of seq){
    const ok = fire(n,p);
    seen.push({ ev:n, ok });
    await new Promise(r=>setTimeout(r,180));
  }
  await new Promise(r=>setTimeout(r,800));
  fire('script:end', { completed:true });
  await new Promise(r=>setTimeout(r,900));
  return { seen, status: game?.currentStatus };
})()`);
console.log('A4 fire:', JSON.stringify(res.seen));
console.log('A4 status:', res.status);
await sleep(1200);
const shot=await send('Page.captureScreenshot',{format:'png'});
await writeFile(join(OUT,'h1-applied.png'),Buffer.from(shot.result.data,'base64'));
chrome.kill();process.exit(0);
