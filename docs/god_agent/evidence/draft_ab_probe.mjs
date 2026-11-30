import { readFileSync } from 'node:fs';
const s = JSON.parse(readFileSync(process.env.APPDATA + '/com.noiq.ling-chat/settings.json','utf8'));
const cfg = s['llm.providers'][0];

const DRAFT = '现在给接下来的对话写一段小剧本，给正在进行的对话引入新的变化。\n只输出一个 JSON 对象，形如 {"title":"标题","summary":"为什么这样安排","events":[{"type":"narration","arguments":{}}]}。\nevents 写 8 到 12 条，type 只能取 narration / player / background / background_effect / present_pic / music / sound / ambient 之一。';
const REF = [
 '可用的 events 类型与字段（arguments 只能写下列键，键名大小写照抄）：',
 '- narration：text（旁白文本） 必填，displayName（说话人标签）',
 '- player：text（台词） 必填，displayName（显示名）',
 '- background：imagePath（背景图） 必填，transition（过渡时长（秒））',
 '- background_effect：effect（特效） 必填 可选值：None/rain/snow/sakura/fog',
 '- present_pic：imagePath（图片） 必填，scale（缩放）',
 '- music：musicPath（音乐） 必填，playbackSpeed（播放速度）',
 '- sound：soundPath（音效） 必填',
 '- ambient：ambientPath（环境音），volume（音量），loop（循环），stop（停止该轨），fade（淡入淡出）',
 '另有公共字段 duration（秒）：负数或省略表示等玩家点击，0 立即继续。',
].join('\n');

const CONVOS=[
 [{role:'user',content:'今天的天气真好，我们去外面走走吧'},{role:'assistant',content:'好啊，外面的风吹着很舒服。'}],
 [{role:'user',content:'逛了一圈有点饿了，附近有什么吃的吗'},{role:'assistant',content:'街角那家面馆还开着，老板总留一盏灯。'}],
];
const PRIOR = '上一段已演过：标题「晴日散步」。安排是 户外散步 → 遇到一只猫 → 猫的项圈上挂着旧名牌。';

const ALLOWED={narration:['text','displayName','duration'],player:['text','displayName','duration'],
 background:['imagePath','transition','duration'],background_effect:['effect','duration'],
 present_pic:['imagePath','scale','duration'],music:['musicPath','playbackSpeed','duration'],
 sound:['soundPath','duration'],ambient:['ambientPath','volume','loop','stop','fade','duration']};

async function gen(convo, prior){
  const msgs=[{role:'system',content:DRAFT},{role:'system',content:REF}];
  if(prior) msgs.push({role:'system',content:'【上文剧本】'+prior});
  msgs.push(...convo);
  const res=await fetch(cfg.base_url+'/chat/completions',{method:'POST',
    headers:{'Content-Type':'application/json',Authorization:'Bearer '+cfg.api_key},
    body:JSON.stringify({model:cfg.model,messages:msgs,temperature:0.7})});
  const j=await res.json();
  const raw=j.choices[0].message.content||'';
  return JSON.parse(raw.slice(raw.indexOf('{'),raw.lastIndexOf('}')+1));
}

for(let i=0;i<2;i++){
  const o=await gen(CONVOS[i], i===1?PRIOR:null);
  const evs=o.events||[];
  let bad=0;
  for(const e of evs){
    const illegal=Object.keys(e.arguments||{}).filter(k=>!(ALLOWED[e.type]||[]).includes(k));
    if(illegal.length){bad++;console.log('  非法键',e.type,illegal.join(','));}
  }
  const inRange = evs.length>=8 && evs.length<=12;
  console.log('A'+(i===0?'3':'7')+' title='+JSON.stringify(o.title)+' events='+evs.length+' 范围内='+inRange+' 非法键事件='+bad);
  console.log('   summary:', (o.summary||'').slice(0,70));
  console.log('   类型:', evs.map(e=>e.type).join(','));
}
