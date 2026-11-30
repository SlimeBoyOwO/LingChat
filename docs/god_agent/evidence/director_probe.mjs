// 导演 Agent 取证：node director_probe.mjs [a1|a2|a37|a6]
import { readFileSync } from 'node:fs';
const cfg = JSON.parse(readFileSync(process.env.APPDATA + '/com.noiq.ling-chat/settings.json', 'utf8'))['llm.providers'][0];
const PERSONA = '你是这场对话的导演，站在舞台之外观察现场，负责安排剧情走向。玩家会告诉你想要什么，'
  + '你据此调整场景、氛围与角色的处境，但不要代替角色说话。需要动手改舞台时调用提供的工具；每笔调用都会真的生效。';
const DRAFT = '现在给接下来的对话写一段小剧本。只输出 JSON：{"title":"","summary":"","events":[{"type":"narration","arguments":{}}]}。events 写 8 到 12 条。';
const REF = ['arguments 只能写下列键：', '- narration：text 必填，displayName', '- player：text 必填',
  '- background：imagePath 必填，transition', '- background_effect：effect 必填 可选值：None/rain/snow/sakura/fog',
  '- present_pic：imagePath 必填，scale', '- music：musicPath 必填，playbackSpeed',
  '- sound：soundPath 必填', '- ambient：ambientPath，volume，loop，stop，fade',
  '公共字段 duration（秒）：负数或省略等玩家点击，0 立即继续。'].join('\n');
const EV = { narration: { p: { text: 's', displayName: 's' }, r: ['text'] }, player: { p: { text: 's' }, r: ['text'] },
  background: { p: { imagePath: 's', transition: 'n' }, r: ['imagePath'] }, background_effect: { p: { effect: 's' }, r: ['effect'] },
  present_pic: { p: { imagePath: 's', scale: 'n' }, r: ['imagePath'] }, music: { p: { musicPath: 's', playbackSpeed: 'n' }, r: ['musicPath'] },
  sound: { p: { soundPath: 's' }, r: ['soundPath'] }, ambient: { p: { ambientPath: 's', volume: 'n', stop: 'b' }, r: [] } };
const T = { s: 'string', n: 'number', b: 'boolean' };
const tools = [
  { type: 'function', function: { name: 'director_scene_lookup', description: '查询舞台状态', parameters: { type: 'object', properties: {}, required: [], additionalProperties: false } } },
  { type: 'function', function: { name: 'director_list_events', description: '列出可执行事件', parameters: { type: 'object', properties: {}, required: [], additionalProperties: false } } },
  ...Object.entries(EV).map(([k, v]) => ({ type: 'function', function: { name: 'director_' + k, description: '导演事件 ' + k,
    parameters: { type: 'object', properties: Object.fromEntries(Object.entries(v.p).map(([a, b]) => [a, { type: T[b] }])), required: v.r, additionalProperties: false } } })),
];
const chat = async (messages, extra = {}) => {
  const r = await fetch(cfg.base_url + '/chat/completions', { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + cfg.api_key },
    body: JSON.stringify({ model: cfg.model, messages, temperature: 0.5, ...extra }) });
  const j = await r.json();
  if (!r.ok) throw new Error('HTTP ' + r.status);
  return j.choices[0].message;
};
const parse = (raw) => JSON.parse(raw.slice(raw.indexOf('{'), raw.lastIndexOf('}') + 1));

async function a1() {
  const scene = JSON.stringify({ ok: true, mode: '自由对话', background: 'D:/g/白天.webp', background_music: 'None', present_role_ids: [1] });
  const list = JSON.stringify({ ok: true, events: Object.keys(EV).map((k) => ({ type: k, available: true })) });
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

const draft = async (convo, prior) => {
  const msgs = [{ role: 'system', content: DRAFT }, { role: 'system', content: REF }];
  if (prior) msgs.push({ role: 'system', content: '【上文剧本】' + prior });
  const o = parse((await chat([...msgs, ...convo], { temperature: 0.7 })).content || '');
  const ALLOWED = { narration: ['text', 'displayName', 'duration'], player: ['text', 'displayName', 'duration'],
    background: ['imagePath', 'transition', 'duration'], background_effect: ['effect', 'duration'],
    present_pic: ['imagePath', 'scale', 'duration'], music: ['musicPath', 'playbackSpeed', 'duration'],
    sound: ['soundPath', 'duration'], ambient: ['ambientPath', 'volume', 'loop', 'stop', 'fade', 'duration'] };
  const evs = o.events || [];
  const bad = evs.filter((e) => Object.keys(e.arguments || {}).some((k) => !(ALLOWED[e.type] || []).includes(k))).length;
  return { title: o.title, n: evs.length, bad, seq: evs.map((e) => e.type).join(',') };
};

async function a37() {
  const r1 = await draft([{ role: 'user', content: '今天的天气真好，我们去外面走走吧' }, { role: 'assistant', content: '好啊。' }]);
  const r2 = await draft([{ role: 'user', content: '逛了一圈有点饿了' }, { role: 'assistant', content: '街角那家面馆还开着。' }],
    '已演过：标题「晴日散步」，户外散步 → 遇到一只猫 → 项圈上挂着旧名牌。');
  for (const [t, r] of [['A3', r1], ['A7', r2]]) console.log(t, 'title=' + JSON.stringify(r.title), 'events=' + r.n, '非法键=' + r.bad, '\n  类型:', r.seq);
}

async function a6() {
  const recent = '【最近对话】\n[旁白] 雨点忽然落下来\n[1] 角色甲: 怎么突然就下雨了。';
  const prior = '【上文剧本】\n标题：晴天里的一场骤雨\n设计说明：用一封没有署名的信作为悬念，再让天气突变。';
  const q = '你上一段小剧本的标题是什么？设计上想解决什么问题？只答这两点。';
  const w = await chat([{ role: 'system', content: PERSONA + '\n\n' + recent + '\n\n' + prior }, { role: 'user', content: q }], { temperature: 0.3 });
  const n = await chat([{ role: 'system', content: PERSONA + '\n\n' + recent }, { role: 'user', content: q }], { temperature: 0.3 });
  console.log('[有上文剧本]', (w.content || '').replace(/\n/g, ' ').slice(0, 150));
  console.log('[无上文剧本]', (n.content || '').replace(/\n/g, ' ').slice(0, 150));
}

const C = { a1, a2, a37, a6 };
const k = process.argv[2] || 'a1';
if (C[k]) await C[k](); else console.log('用法: [a1|a2|a37|a6]');
