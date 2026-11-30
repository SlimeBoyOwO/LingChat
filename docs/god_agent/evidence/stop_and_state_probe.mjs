import { spawn } from 'node:child_process';
import { mkdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
const CHROME='C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';
const PORT=9543; await mkdir(join('D:\\tmp','cp'+PORT),{recursive:true});
const MOCK = await readFile('D:\\tmp\\mock_tauri.js','utf8');
const EVMOCK = await readFile('D:\\tmp\\mock_events.js','utf8');
const chrome=spawn(CHROME,['--headless=new','--no-sandbox','--disable-breakpad','--no-first-run','--no-default-browser-check','--hide-scrollbars','--force-device-scale-factor=1','--enable-unsafe-swiftshader','--remote-debugging-port='+PORT,'--user-data-dir='+join('D:\\tmp','cp'+PORT),'--window-size=1440,960','about:blank'],{stdio:'ignore'});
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
const ev=async e=>{const r=await send('Runtime.evaluate',{expression:e,awaitPromise:true,returnByValue:true});
  if(r.result?.exceptionDetails) return 'EXC:'+(r.result.exceptionDetails.exception?.description||'').slice(0,300);
  return r.result?.result?.value;};

console.log('store 类型:', await ev(`(()=>{
  const p=document.querySelector('#app').__vue_app__.config.globalProperties.$pinia;
  const d=p._s.get('director');
  return { hasLoadState: typeof d.loadState, hasStop: typeof d.stop, keys:Object.keys(d).slice(0,8) };
})()`));

const a8 = await ev(`(async()=>{
  const p=document.querySelector('#app').__vue_app__.config.globalProperties.$pinia;
  const d=p._s.get('director');
  d.ready=false;
  await d.loadState();
  return { saveId:d.saveId, title:d.draft?.draft?.title ?? null, state:d.draft?.state, draftEnabled:d.draftEnabled, interval:d.draftInterval };
})()`);
console.log('A8 状态:', JSON.stringify(a8));

const a10 = await ev(`(async()=>{
  const p=document.querySelector('#app').__vue_app__.config.globalProperties.$pinia;
  const d=p._s.get('director');
  const n0=d.messages.length;
  d.running=true;
  d.streaming={content:'雨线斜斜地落下来，砸在遮阳棚的木条上',reasoning:''};
  d.stop();
  await new Promise(r=>setTimeout(r,900));
  const last=d.messages[d.messages.length-1];
  return { before:n0, after:d.messages.length, running:d.running, streaming:d.streaming,
           lastRole:last?.role, lastContent:(last?.content||'').slice(0,22) };
})()`);
console.log('A10 停止:', JSON.stringify(a10));
chrome.kill();process.exit(0);
