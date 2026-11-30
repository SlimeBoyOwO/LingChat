import { readFileSync } from 'node:fs';
const s = JSON.parse(readFileSync(process.env.APPDATA + '/com.noiq.ling-chat/settings.json','utf8'));
const cfg = s['llm.providers'][0];

const PERSONA = '你是这场对话的导演，站在舞台之外观察现场，负责安排剧情走向。';

const PRIOR = [
  '【上文剧本】',
  '标题：晴天里的一场骤雨',
  '设计说明：用长椅上一封没有署名的信作为悬念，再让天气突变下起雨。',
  '执行结果：',
  '- narration 已投递：雨点忽然落下来，砸在长椅的木条上',
  '- background 已投递：夜晚.webp',
].join('\n');

const RECENT = [
  '【最近对话】',
  '[旁白] 雨点忽然落下来，砸在长椅的木条上',
  '[1] 角色甲: 怎么突然就下雨了。',
  '[0] 玩家: 那封信还在这儿呢。',
].join('\n');

const ask = async (sys,q) => {
  const res = await fetch(cfg.base_url+'/chat/completions',{method:'POST',
    headers:{'Content-Type':'application/json',Authorization:'Bearer '+cfg.api_key},
    body:JSON.stringify({model:cfg.model,messages:[{role:'system',content:sys},{role:'user',content:q}],temperature:0.3})});
  const j=await res.json();
  return j.choices[0].message.content||'';
};

// A6 测的是「导演知道自己刚安排过什么」——这只能由上文剧本段提供
const q = '你上一段小剧本的标题是什么？设计上想解决什么问题？只答这两点。';
const withPrior = PERSONA+'\n\n'+RECENT+'\n\n'+PRIOR;
const without  = PERSONA+'\n\n'+RECENT;
console.log('[有上文剧本]', (await ask(withPrior,q)).replace(/\n/g,' ').slice(0,180));
console.log('[无上文剧本]', (await ask(without, q)).replace(/\n/g,' ').slice(0,180));
