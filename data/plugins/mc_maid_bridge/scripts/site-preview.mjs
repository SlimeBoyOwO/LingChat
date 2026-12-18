// 建筑蓝图适配：skill 产出的 build.nbt + 模组扫描的地形 → 施工格子与带地形的预览 NBT。
// 以 script_run 运行：只读插件目录与工作目录，只写工作目录。
// 输入：build.nbt、site.json（maid_site_scan 回执的 data）、plan.json（建造区与对位）。
// 输出：out/cells.json、out/preview.nbt；标准输出一行 JSON 摘要，校验失败时非零退出。
import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const entry = path.join(
  here,
  "..",
  "skills",
  "minecraft-builder-skill",
  "node_modules",
  "@mattzh72",
  "lodestone",
  "lib",
  "index.js",
);
const { BlockState, NbtFile, Structure } = await import(pathToFileURL(entry).href);

function fail(message) {
  console.error(message);
  process.exit(2);
}

function stateKey(state) {
  const props = Object.entries(state.getProperties());
  const name = state.getName().toString();
  if (props.length === 0) return name;
  return `${name}[${props.map(([key, value]) => `${key}=${value}`).join(",")}]`;
}

// 门的上半格由原版放置逻辑随下半格一起放出来，施工清单里不单列
function skipForBuild(name, props) {
  return name.endsWith("_door") && props.half === "upper";
}

const plan = JSON.parse(await fs.readFile("plan.json", "utf8"));
const site = JSON.parse(await fs.readFile("site.json", "utf8"));
const bytes = await fs.readFile("build.nbt");
const build = Structure.fromNbt(NbtFile.read(new Uint8Array(bytes)).root);

const zone = plan.zone;
const size = build.getSize();
if (size[0] !== zone[0] || size[1] !== zone[1] || size[2] !== zone[2]) {
  fail(
    `结构尺寸是 [${size.join(", ")}]，必须正好是建造区 [${zone.join(", ")}]：` +
      "用 api.createStructure(" + JSON.stringify(zone) + ")，在里面放建筑",
  );
}

const cells = [];
const carved = [];
const materials = new Map();
let minY = Infinity;
let maxY = -Infinity;
for (const block of build.getBlocks()) {
  const name = block.state.getName().toString();
  const [x, y, z] = block.pos;
  if (name === "minecraft:air" || name === "minecraft:cave_air" || name === "minecraft:void_air") {
    carved.push([x, y, z]);
    continue;
  }
  const props = block.state.getProperties();
  if (skipForBuild(name, props)) continue;
  const cell = {
    x: x + plan.shift[0],
    y: y + plan.shift[1],
    z: z + plan.shift[2],
    block: name,
  };
  if (props.facing) cell.facing = props.facing;
  cell.state = stateKey(block.state);
  cells.push(cell);
  materials.set(name, (materials.get(name) ?? 0) + 1);
  minY = Math.min(minY, y);
  maxY = Math.max(maxY, y);
}
if (cells.length === 0) fail("结构里一个方块都没有");
if (cells.length > plan.max_cells) {
  fail(`方块太多：${cells.length} 格，上限 ${plan.max_cells} 格。缩小规模、把实心体改成空心或减少装饰`);
}

// 预览：先铺扫描到的地形，再按建筑覆盖；建筑里显式写的空气会挖掉对应的地形格
const previewSize = site.size;
const placed = new Map();
const keyOf = (x, y, z) => `${x},${y},${z}`;
const inside = (x, y, z) =>
  x >= 0 && y >= 0 && z >= 0 && x < previewSize[0] && y < previewSize[1] && z < previewSize[2];
const flat = site.blocks ?? [];
for (let i = 0; i + 3 < flat.length; i += 4) {
  const state = site.palette[flat[i + 3]];
  if (state && inside(flat[i], flat[i + 1], flat[i + 2])) {
    placed.set(keyOf(flat[i], flat[i + 1], flat[i + 2]), state);
  }
}
const [ox, oy, oz] = plan.place;
for (const [x, y, z] of carved) placed.delete(keyOf(x + ox, y + oy, z + oz));
for (const block of build.getBlocks()) {
  const name = block.state.getName().toString();
  if (name.endsWith("air")) continue;
  const [x, y, z] = block.pos;
  if (inside(x + ox, y + oy, z + oz)) placed.set(keyOf(x + ox, y + oy, z + oz), stateKey(block.state));
}

const preview = new Structure(previewSize);
for (const [key, state] of placed) {
  const pos = key.split(",").map(Number);
  try {
    const parsed = BlockState.parse(state);
    preview.addBlock(pos, parsed.getName().toString(), parsed.getProperties());
  } catch {
    // 预览用的默认资源包认不出的模组方块直接略过
  }
}

await fs.mkdir("out", { recursive: true });
await fs.writeFile("out/preview.nbt", preview.writeNbt({ name: "", dataVersion: 3465, compression: "gzip" }));
await fs.writeFile("out/cells.json", JSON.stringify({ origin: "anchor", cells }));

const top = [...materials.entries()]
  .sort((a, b) => b[1] - a[1])
  .slice(0, 12)
  .map(([block, count]) => ({ block, count }));
// 施工帧只认方块与朝向；完整方块状态留在 out/cells.json 与预览里
const buildCells = cells.map((cell) =>
  cell.facing
    ? { x: cell.x, y: cell.y, z: cell.z, block: cell.block, facing: cell.facing }
    : { x: cell.x, y: cell.y, z: cell.z, block: cell.block },
);
console.log(
  JSON.stringify({
    ok: true,
    cells: cells.length,
    height: maxY - minY + 1,
    materials: top,
    kinds: materials.size,
    build: buildCells,
  }),
);
