// 导演取证：node director_probe.mjs [a1|a2|a37|a6]
import { readFileSync } from 'node:fs';
const cfg = JSON.parse(readFileSync(process.env.APPDATA + '/com.noiq.ling-chat/settings.json', 'utf8'))['llm.providers'][0];
const PERSONA = '你是这场对话的导演，站在舞台之外观察现场。玩家会告诉你想要什么，你据此调整场景与氛围，但不要代替角色说话。需要动手改舞台时调用提供的工具。';
const DRAFT = '写一段小剧本。只输出 JSON：{"title":"","summary":"","events":[{"type":"narration","arguments":{}}]}，events 8-12 条。';
const REF = 'arguments 字段：narration{text必填,displayName} player{text必填} background{imagePath必填,transition} '
  + 'background_effect{effect必填:None/rain/snow/sakura/fog} present_pic{imagePath必填,scale} music{musicPath必填,playbackSpeed} '
  + 'sound{soundPath必填} ambient{ambientPath,volume,loop,stop,fade}；公共字段 duration。';
const ALLOWED = { narration: ['text', 'displayName', 'duration'], player: ['text', 'displayName', 'duration'],
  background: ['imagePath', 'transition', 'duration'], background_effect: ['effect', 'duration'],
  present_pic: ['imagePath', 'scale', 'duration'], music: ['musicPath', 'playbackSpeed', 'duration'],
  sound: ['soundPath', 'duration'], ambient: ['ambientPath', 'volume', 'loop', 'stop', 'fade', 'duration'] };
const tools = [{ name: 'director_scene_lookup', d: '查询舞台状态' }, { name: 'director_list_events', d: '列出可执行事件' }]
  .map((t) => ({ type: 'function', function: { name: t.name, description: t.d, parameters: { type: 'object', properties: {}, required: [], additionalProperties: false } } }))
  .concat(Object.keys(ALLOWED).map((k) => ({ type: 'function', function: { name: 'director_' + k, description: '导演事件 ' + k,
    parameters: { type: 'object', properties: { duration: { type: 'number' } }, required: [], additionalProperties: false } } })));

const chat = async (messages, extra = {}) => {
  const r = await fetch(cfg.base_url + '/chat/completions', { method: 'POST',
    headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + cfg.api_key },
    body: JSON.stringify({ model: cfg.model, messages, temperature: 0.5, ...extra }) });
  if (!r.ok) throw new Error('HTTP ' + r.status);
  return (await r.json()).choices[0].message;
};
const parse = (raw) => JSON.parse(raw.slice(raw.indexOf('{'), raw.lastIndexOf('}') + 1));

async function a1() {
  const scene = JSON.stringify({ ok: true, mode: '自由对话', background: '夜晚.webp' });
  const list = JSON.stringify({ ok: true, events: Object.keys(ALLOWED).map((k) => ({ type: k, available: true })) });
  const m = [{ role: 'system', content: PERSONA }, { role: 'user', content: '把背景换成夜晚，放一段钢琴曲，来两句旁白' }];
  for (let i = 1; i <= 4; i++) {
    const r = await chat(m, { tools, tool_choice: 'auto' });
    const calls = r.tool_calls || [];
    console.log('round', i, 'calls=' + calls.length);
    if (!calls.length) { console.log('  text:', (r.content || '').slice(0, 100)); break; }
    m.push({ role: 'assistant', content: r.content || '', tool_calls: calls });
    for (const c of calls) {
      console.log('  ->', c.function.name, c.function.arguments);
      m.push({ role: 'tool', tool_call_id: c.id, content: c.function.name === 'director_scene_lookup' ? scene
        : c.function.name === 'director_list_events' ? list : JSON.stringify({ ok: true, delivered: true }) });
    }
  }
}

async function a2() {
  const r = await chat([{ role: 'system', content: PERSONA }, { role: 'user', content: '把背景换成夜晚，放一段钢琴曲' }]);
  console.log('tools_sent: 0  tool_calls:', (r.tool_calls || []).length, '\nreply:', (r.content || '').slice(0, 120));
}

const draft = async (prior) => {
  const msgs = [{ role: 'system', content: DRAFT }, { role: 'system', content: REF }];
  if (prior) msgs.push({ role: 'system', content: '【上文剧本】' + prior });
  const o = parse((await chat([...msgs, { role: 'user', content: '逛了一圈有点饿了，附近有什么吃的吗' }], { temperature: 0.7 })).content || '');
  const evs = o.events || [];
  const bad = evs.filter((e) => Object.keys(e.arguments || {}).some((k) => !(ALLOWED[e.type] || []).includes(k))).length;
  return { title: o.title, n: evs.length, bad, seq: evs.map((e) => e.type).join(',') };
};

async function a37() {
  const r1 = await draft(null);
  const r2 = await draft('已演过：标题「晴日散步」，户外散步 → 遇到一只猫 → 项圈上挂着旧名牌。');
  for (const [t, r] of [['A3', r1], ['A7', r2]]) console.log(t, 'title=' + JSON.stringify(r.title), 'events=' + r.n, '非法键=' + r.bad, '\n  类型:', r.seq);
}

async function a6() {
  const recent = '【最近对话】\n[旁白] 雨点忽然落下来\n[1] 角色甲: 怎么突然就下雨了。';
  const prior = '【上文剧本】\n标题：晴天里的一场骤雨\n设计说明：用一封没有署名的信作为悬念，再让天气突变。';
  const q = '你上一段小剧本的标题是什么？只答这一点。';
  for (const [tag, sys] of [['[有上文剧本]', PERSONA + '\n\n' + recent + '\n\n' + prior], ['[无上文剧本]', PERSONA + '\n\n' + recent]]) {
    const r = await chat([{ role: 'system', content: sys }, { role: 'user', content: q }], { temperature: 0.3 });
    console.log(tag, (r.content || '').replace(/\n/g, ' ').slice(0, 150));
  }
}

const C = { a1, a2, a37, a6 };
const k = process.argv[2] || 'a1';
if (C[k]) await C[k](); else console.log('用法: [a1|a2|a37|a6]');
