import { readFileSync } from 'node:fs';
const s = JSON.parse(readFileSync(process.env.APPDATA + '/com.noiq.ling-chat/settings.json','utf8'));
const cfg = s['llm.providers'][0];

// 闸门关闭时：不下发任何工具定义（与 run.rs 的 tools_enabled=false 分支一致）
const SYSTEM = '你是这场对话的导演，站在舞台之外观察现场。需要动手改舞台时调用提供的工具；每笔调用都会真的生效，失败会返回原因。';

const res = await fetch(cfg.base_url + '/chat/completions', {
  method:'POST',
  headers:{'Content-Type':'application/json', Authorization:'Bearer '+cfg.api_key},
  body: JSON.stringify({
    model: cfg.model,
    messages:[
      { role:'system', content: SYSTEM },
      { role:'user', content:'把背景换成夜晚，放一段钢琴曲' },
    ],
    temperature: 0.3,
  }),
});
const j = await res.json();
if(!res.ok){ console.log('HTTP',res.status); process.exit(1); }
const m = j.choices[0].message;
console.log('tools_sent: 0 (gate closed)');
console.log('tool_calls:', (m.tool_calls||[]).length);
console.log('reply:', JSON.stringify(m.content||'').slice(0,300));
