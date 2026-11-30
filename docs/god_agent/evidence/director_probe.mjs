// 导演 Agent 取证脚本集合：node director_probe.mjs <case>
// 用配置里的 LLM 直连，验证 A1/A2/A3/A6/A7。截图与 UI 取证见同目录 PNG。
import { readFileSync } from 'node:fs';

const s = JSON.parse(readFileSync(process.env.APPDATA + '/com.noiq.ling-chat/settings.json', 'utf8'));
const cfg = s['llm.providers'][0];

const PERSONA = '你是这场对话的导演，站在舞台之外观察现场，负责安排剧情走向。玩家会告诉你想要什么，'
  + '你据此调整场景、氛围与角色的处境，但不要代替角色说话。需要动手改舞台时调用提供的工具；每笔调用都会真的生效，失败会返回原因。';

const DRAFT = '现在给接下来的对话写一段小剧本，给正在进行的对话引入新的变化。\n只输出 JSON：'
  + '{"title":"","summary":"","events":[{"type":"narration","arguments":{}}]}。events 写 8 到 12 条。';

const REF = ['可用的 events 类型与字段（arguments 只能写下列键，键名大小写照抄）：',
  '- narration：text（旁白文本） 必填，displayName（说话人标签）',
  '- player：text（台词） 必填，displayName（显示名）',
  '- background：imagePath（背景图） 必填，transition（过渡时长）',
  '- background_effect：effect（特效） 必填 可选值：None/rain/snow/sakura/fog',
  '- present_pic：imagePath（图片） 必填，scale（缩放）',
  '- music：musicPath（音乐） 必填，playbackSpeed（播放速度）',
  '- sound：soundPath（音效） 必填',
  '- ambient：ambientPath（环境音），volume，loop，stop，fade',
  '另有公共字段 duration（秒）：负数或省略表示等玩家点击，0 立即继续。'].join('\n');

const EVENTS = {
  narration: { d: '导演事件「旁白」', p: { text: { type: 'string' }, displayName: { type: 'string' } }, r: ['text'] },
  player: { d: '导演事件「玩家台词」', p: { text: { type: 'string' } }, r: ['text'] },
  background: { d: '导演事件「背景」', p: { imagePath: { type: 'string' }, transition: { type: 'number' } }, r: ['imagePath'] },
  background_effect: { d: '导演事件「背景特效」', p: { effect: { type: 'string', enum: ['None', 'rain', 'snow', 'sakura', 'fog'] } }, r: ['effect'] },
  present_pic: { d: '导演事件「插图」', p: { imagePath: { type: 'string' }, scale: { type: 'number' } }, r: ['imagePath'] },
  music: { d: '导演事件「背景音乐」', p: { musicPath: { type: 'string' }, playbackSpeed: { type: 'number' } }, r: ['musicPath'] },
  sound: { d: '导演事件「音效」', p: { soundPath: { type: 'string' } }, r: ['soundPath'] },
  ambient: { d: '导演事件「环境音」', p: { ambientPath: { type: 'string' }, volume: { type: 'number' }, stop: { type: 'boolean' } }, r: [] },
};

const tools = [
  { type: 'function', function: { name: 'director_scene_lookup', description: '查询舞台此刻的状态', parameters: { type: 'object', properties: {}, required: [], additionalProperties: false } } },
  { type: 'function', function: { name: 'director_list_events', description: '列出能执行的事件类型与参数', parameters: { type: 'object', properties: {}, required: [], additionalProperties: false } } },
  ...Object.entries(EVENTS).map(([k, v]) => ({
    type: 'function',
    function: {
      name: 'director_' + k, description: v.d,
      parameters: { type: 'object', properties: { ...v.p, duration: { type: 'number' } }, required: v.r, additionalProperties: false },
    },
  })),
];

const chat = async (messages, extra = {}) => {
  const res = await fetch(cfg.base_url + '/chat/completions', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + cfg.api_key },
    body: JSON.stringify({ model: cfg.model, messages, temperature: 0.5, ...extra }),
  });
  const j = await res.json();
  if (!res.ok) throw new Error('HTTP ' + res.status + ' ' + JSON.stringify(j).slice(0, 200));
  return j.choices[0].message;
};

const parseJson = (raw) => JSON.parse(raw.slice(raw.indexOf('{'), raw.lastIndexOf('}') + 1));

async function a1() {
  const scene = JSON.stringify({ ok: true, mode: '自由对话', background: 'D:/g/白天.webp', background_music: 'None', background_effect: 'None', present_role_ids: [1] });
  const list = JSON.stringify({ ok: true, events: Object.keys(EVENTS).map((k) => ({ type: k, available: true })) });
  const msgs = [{ role: 'system', content: PERSONA }, { role: 'user', content: '把背景换成夜晚，放一段钢琴曲，来两句旁白' }];
  for (let round = 1; round <= 4; round++) {
    const m = await chat(msgs, { tools, tool_choice: 'auto' });
    const calls = m.tool_calls || [];
    console.log('round', round, 'calls=' + calls.length);
    if (!calls.length) { console.log('  text:', (m.content || '').slice(0, 120)); break; }
    msgs.push({ role: 'assistant', content: m.content || '', tool_calls: calls });
    for (const c of calls) {
      console.log('  ->', c.function.name, c.function.arguments);
      const out = c.function.name === 'director_scene_lookup' ? scene
        : c.function.name === 'director_list_events' ? list
        : JSON.stringify({ ok: true, delivered: true, event: c.function.name.replace('director_', '') });
      msgs.push({ role: 'tool', tool_call_id: c.id, content: out });
    }
  }
}

async function a2() {
  const m = await chat([{ role: 'system', content: PERSONA }, { role: 'user', content: '把背景换成夜晚，放一段钢琴曲' }]);
  console.log('tools_sent: 0 (gate closed)  tool_calls:', (m.tool_calls || []).length);
  console.log('reply:', (m.content || '').slice(0, 160));
}

async function draft(convo, prior) {
  const msgs = [{ role: 'system', content: DRAFT }, { role: 'system', content: REF }];
  if (prior) msgs.push({ role: 'system', content: '【上文剧本】' + prior });
  msgs.push(...convo);
  const m = await chat(msgs, { temperature: 0.7 });
  const o = parseJson(m.content || '');
  const ALLOWED = {
    narration: ['text', 'displayName', 'duration'], player: ['text', 'displayName', 'duration'],
    background: ['imagePath', 'transition', 'duration'], background_effect: ['effect', 'duration'],
    present_pic: ['imagePath', 'scale', 'duration'], music: ['musicPath', 'playbackSpeed', 'duration'],
    sound: ['soundPath', 'duration'], ambient: ['ambientPath', 'volume', 'loop', 'stop', 'fade', 'duration'],
  };
  const evs = o.events || [];
  let bad = 0;
  for (const e of evs) if (Object.keys(e.arguments || {}).some((k) => !(ALLOWED[e.type] || []).includes(k))) bad++;
  return { title: o.title, n: evs.length, bad, seq: evs.map((e) => e.type).join(','), summary: (o.summary || '').slice(0, 60) };
}

async function a37() {
  const r1 = await draft([{ role: 'user', content: '今天的天气真好，我们去外面走走吧' }, { role: 'assistant', content: '好啊，外面的风吹着很舒服。' }]);
  const r2 = await draft([{ role: 'user', content: '逛了一圈有点饿了，附近有什么吃的吗' }, { role: 'assistant', content: '街角那家面馆还开着，老板总留一盏灯。' }],
    '已演过：标题「晴日散步」，安排是 户外散步 → 遇到一只猫 → 猫的项圈上挂着旧名牌。');
  for (const [tag, r] of [['A3', r1], ['A7', r2]]) {
    console.log(tag, 'title=' + JSON.stringify(r.title), 'events=' + r.n, '非法键=' + r.bad);
    console.log('   summary:', r.summary);
    console.log('   类型:', r.seq);
  }
}

async function a6() {
  const recent = ['【最近对话】', '[旁白] 雨点忽然落下来，砸在长椅的木条上', '[1] 角色甲: 怎么突然就下雨了。'].join('\n');
  const prior = ['【上文剧本】', '标题：晴天里的一场骤雨',
    '设计说明：用长椅上一封没有署名的信作为悬念，再让天气突变下起雨。',
    '执行结果：- narration 已投递：雨点忽然落下来'].join('\n');
  const q = '你上一段小剧本的标题是什么？设计上想解决什么问题？只答这两点。';
  const withP = (await chat([{ role: 'system', content: PERSONA + '\n\n' + recent + '\n\n' + prior }, { role: 'user', content: q }], { temperature: 0.3 })).content;
  const noP = (await chat([{ role: 'system', content: PERSONA + '\n\n' + recent }, { role: 'user', content: q }], { temperature: 0.3 })).content;
  console.log('[有上文剧本]', (withP || '').replace(/\n/g, ' ').slice(0, 160));
  console.log('[无上文剧本]', (noP || '').replace(/\n/g, ' ').slice(0, 160));
}

const CASES = { a1, a2, a37, a6 };
const name = process.argv[2] || 'a1';
if (CASES[name]) await CASES[name]();
else console.log('用法: node director_probe.mjs [' + Object.keys(CASES).join('|') + ']');
