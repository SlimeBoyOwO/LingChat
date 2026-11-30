import { readFileSync } from 'node:fs';
const s = JSON.parse(readFileSync(process.env.APPDATA + '/com.noiq.ling-chat/settings.json','utf8'));
const cfg = s['llm.providers'][0];

const EVENTS = {
  narration: { desc:'导演事件「旁白」（叙事）。必填：text', props:{ text:{type:'string',description:'旁白文本'}, displayName:{type:'string',description:'说话人标签'} }, req:['text'] },
  background: { desc:'导演事件「背景」（演出）。必填：imagePath', props:{ imagePath:{type:'string',description:'背景图'}, transition:{type:'number',description:'过渡时长（秒）'} }, req:['imagePath'] },
  background_effect: { desc:'导演事件「背景特效」（演出）。必填：effect', props:{ effect:{type:'string',description:'特效',enum:['None','rain','snow','sakura','fog']} }, req:['effect'] },
  music: { desc:'导演事件「背景音乐」（声音）。必填：musicPath', props:{ musicPath:{type:'string',description:'音乐'}, playbackSpeed:{type:'number',description:'播放速度'} }, req:['musicPath'] },
  sound: { desc:'导演事件「音效」（声音）。必填：soundPath', props:{ soundPath:{type:'string',description:'音效'} }, req:['soundPath'] },
  ambient: { desc:'导演事件「环境音」（声音）。', props:{ ambientPath:{type:'string',description:'环境音'}, volume:{type:'number'}, stop:{type:'boolean',description:'停止该轨'} }, req:[] },
  player: { desc:'导演事件「玩家台词」（叙事）。必填：text', props:{ text:{type:'string',description:'台词'} }, req:['text'] },
  present_pic: { desc:'导演事件「插图」（演出）。必填：imagePath', props:{ imagePath:{type:'string'}, scale:{type:'number'} }, req:['imagePath'] },
};
const mkTool = ([k,v]) => ({ type:'function', function:{ name:'director_'+k, description:v.desc,
  parameters:{ type:'object', properties:{...v.props, duration:{type:'number',description:'推进节奏'}}, required:v.req, additionalProperties:false } } });
const tools = [
  { type:'function', function:{ name:'director_scene_lookup', description:'查询舞台此刻的状态：背景、音乐、氛围、当前发言者、在场角色', parameters:{type:'object',properties:{},required:[],additionalProperties:false} } },
  { type:'function', function:{ name:'director_list_events', description:'列出导演能执行的事件类型与参数', parameters:{type:'object',properties:{},required:[],additionalProperties:false} } },
  ...Object.entries(EVENTS).map(mkTool),
];

const SCENE = JSON.stringify({ ok:true, mode:'自由对话', background:'D:/g/白天.webp', background_music:'None', background_effect:'None', weather_effect:'None', current_role_id:1, onstage_role_ids:[1], present_role_ids:[1] });
const LIST = JSON.stringify({ ok:true, events:Object.entries(EVENTS).map(([k,v])=>({type:k, available:true})), effects:['None','rain','snow','sakura','fog'] });

const SYSTEM = '你是这场对话的导演，站在舞台之外观察现场，负责安排剧情走向。玩家会告诉你想要什么，你据此调整场景、氛围与角色的处境，但不要代替角色说话。需要动手改舞台时调用提供的工具；每笔调用都会真的生效，失败会返回原因。';

let messages = [
  { role:'system', content: SYSTEM },
  { role:'user', content:'把背景换成夜晚，放一段钢琴曲，来两句旁白' },
];

async function call(msgs){
  const res = await fetch(cfg.base_url + '/chat/completions', {
    method:'POST',
    headers:{'Content-Type':'application/json', Authorization:'Bearer '+cfg.api_key},
    body: JSON.stringify({ model:cfg.model, messages:msgs, tools, tool_choice:'auto', temperature:0.3 }),
  });
  const j = await res.json();
  if(!res.ok) throw new Error('HTTP '+res.status+' '+JSON.stringify(j).slice(0,300));
  return j.choices[0].message;
}

for (let round=0; round<4; round++){
  const m = await call(messages);
  const calls = m.tool_calls || [];
  console.log('--- round '+(round+1)+' calls='+calls.length);
  if (m.content) console.log('  text:', JSON.stringify(m.content).slice(0,150));
  if (!calls.length) break;
  messages.push({ role:'assistant', content:m.content||'', tool_calls: calls });
  for (const c of calls){
    const name = c.function.name;
    console.log('  ->', name, c.function.arguments);
    let out;
    if (name === 'director_scene_lookup') out = SCENE;
    else if (name === 'director_list_events') out = LIST;
    else out = JSON.stringify({ ok:true, delivered:true, event:name.replace('director_',''), source:'director' });
    messages.push({ role:'tool', tool_call_id:c.id, content: out });
  }
}
