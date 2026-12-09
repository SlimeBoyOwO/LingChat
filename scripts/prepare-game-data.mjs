#!/usr/bin/env node
/**
 * 构建前准备默认游戏素材：确保 data/game_data 是从 LingChat-data 数据仓库
 * 获取好的真实文件（含 git-lfs 二进制）。素材与引擎分仓维护，本脚本把外部
 * 素材落到引擎约定的 data/game_data 位置，供后续打包脚本按磁盘文件复制。
 *
 * 获取规则：
 *   - 目标已是 git 仓库：工作树干净时增量 git pull；有未提交改动则保留跳过；
 *     pull 失败且无未跟踪新文件时才转全新重拉。
 *   - 目标存在但不是 git 仓库：拉取后只补缺失文件，不覆盖本地已有素材。
 *   - 目标不存在：直接克隆。
 *   - --force 且目标非 git 仓库：整目录重建覆盖（会移除本地未入库素材）。
 * 重拉或补齐一律先 clone 到 <target>.tmp 并校验无 LFS 指针；任一步失败都不
 * 破坏目标，旧数据原地保留，无需额外备份。
 * 成功后写就绪标记 data/.game_data_ready，--ensure 据此与 characters/scripts
 * 的存在性做快速判断，就绪时完全不联网。
 * 两个源全失败且没有可用素材时退出码为 1；非 --ensure 模式下有旧数据则保留。
 *
 * 用法：
 *   node scripts/prepare-game-data.mjs [--ensure] [--force]
 *     --ensure  仅在默认素材不完整时补齐（dev 启动前的快速检查）
 *     --force   非 git 目标整目录重建（会删除本地未入库素材）
 * 环境变量：
 *   LINGCHAT_DATA_DIR     目标目录，默认 <root>/data/game_data
 *   LINGCHAT_DATA_MIRROR  魔搭镜像源，覆盖默认
 *   LINGCHAT_DATA_GITHUB  GitHub 源，覆盖默认
 *   LINGCHAT_DATA_SKIP    置 1/true 时完全跳过下载，只建空占位目录（供 CI 空跑验证）
 */

import { execSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  rmSync,
  renameSync,
  readdirSync,
  openSync,
  readSync,
  closeSync,
  copyFileSync,
  writeFileSync,
} from "node:fs";
import { join, resolve, dirname, relative } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const projectRoot = resolve(__dirname, "..");

const target = process.env.LINGCHAT_DATA_DIR || join(projectRoot, "data", "game_data");
// 先拉到临时目录，验证完整后再顶替目标，避免拉取失败破坏现有数据。
const tmpDir = `${target}.tmp`;
// 就绪标记放在 game_data 同级，避免被资源暂存/打包脚本复制进安装包。
const markerPath = join(dirname(target), ".game_data_ready");

// 魔搭数据集镜像的默认分支是 master，素材在 main，必须显式指定分支。
const BRANCH = "main";
const SOURCES = [
  [
    "魔搭镜像",
    process.env.LINGCHAT_DATA_MIRROR ||
      "https://www.modelscope.cn/datasets/lingchat-research-studio/LingChat-data-mirror.git",
  ],
  [
    "GitHub",
    process.env.LINGCHAT_DATA_GITHUB ||
      "https://github.com/Stellar-Moon-Team/LingChat-data.git",
  ],
];

const force = process.argv.includes("--force");
const ensure = process.argv.includes("--ensure");

// 移动端开发包使用 data.7z 里的素材，不依赖仓库内的 game_data。
const mobile = ["android", "ios"].includes(process.env.TAURI_ENV_PLATFORM || "");

// CI 空跑开关：置 1/true 时不联网，只保证目标目录存在（空占位），
// 让 tauri_build 的资源路径校验照常通过，安装包不含默认素材。
const skip = ["1", "true", "yes"].includes(
  (process.env.LINGCHAT_DATA_SKIP || "").toLowerCase(),
);

// 工作树里以指针文本形式残留、需要 smudge 成真实文件的二进制扩展名。
const LFS_EXT = new Set([
  "webp", "png", "jpg", "jpeg", "gif", "mp3", "wav", "ogg",
  "ico", "icns", "woff2", "zip", "7z", "safetensors", "onnx",
]);

function log(msg) {
  console.log(`[game-data] ${msg}`);
}

function isGitRepo(dir) {
  return existsSync(join(dir, ".git"));
}

function hasEntries(dir) {
  return existsSync(dir) && readdirSync(dir).some((name) => name !== ".gitkeep");
}

// 默认素材是否可用：角色与剧本目录非空即可撑起默认世界观。
function isDataUsable() {
  return hasEntries(join(target, "characters")) && hasEntries(join(target, "scripts"));
}

// 就绪 = 素材可用，且来路明确（git 仓库或曾成功拉取的标记）。
function isReady() {
  return (isGitRepo(target) || existsSync(markerPath)) && isDataUsable();
}

function writeMarker(sourceName) {
  try {
    mkdirSync(dirname(markerPath), { recursive: true });
    writeFileSync(markerPath, `${sourceName}\n${new Date().toISOString()}\n`);
  } catch {
    // 标记只影响下次是否联网，写失败不影响素材本身
  }
}

// 读工作树文件头部判断是否为未落地的 LFS 指针文本。
function isPointer(filePath) {
  const fd = openSync(filePath, "r");
  try {
    const buf = Buffer.alloc(64);
    const n = readSync(fd, buf, 0, 64, 0);
    return buf.subarray(0, n).toString("latin1").startsWith("version https://git-lfs");
  } finally {
    closeSync(fd);
  }
}

function findPointers(dir) {
  const found = [];
  const stack = [dir];
  while (stack.length) {
    const cur = stack.pop();
    for (const entry of readdirSync(cur, { withFileTypes: true })) {
      if (entry.name === ".git") continue;
      const full = join(cur, entry.name);
      if (entry.isDirectory()) {
        stack.push(full);
        continue;
      }
      const ext = entry.name.slice(entry.name.lastIndexOf(".") + 1).toLowerCase();
      if (LFS_EXT.has(ext) && isPointer(full)) found.push(relative(dir, full));
    }
  }
  return found;
}

// 把一个完整目录顶替到 target：新数据已在 tmp 验证齐全，旧 target 直接替换、无需备份。
function swapIntoTarget(srcDir) {
  if (existsSync(target)) {
    rmSync(target, { recursive: true, force: true });
  }
  renameSync(srcDir, target);
}

// clone + 显式 lfs pull 到指定目录，并校验无残留指针；不干净则抛错。
function fetchInto(dir, name, url) {
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dirname(dir), { recursive: true });
  log(`从${name}克隆 ${BRANCH} 到临时目录 ...`);
  execSync(`git clone --depth 1 -b ${BRANCH} "${url}" "${dir}"`, {
    stdio: "inherit",
    env: { ...process.env, GIT_LFS_SKIP_SMUDGE: "1" },
  });
  execSync(`git -C "${dir}" lfs install --local`, { stdio: "inherit" });
  log(`拉取 LFS 二进制 ...`);
  execSync(`git -C "${dir}" lfs pull`, { stdio: "inherit" });
  const pointers = findPointers(dir);
  if (pointers.length) {
    throw new Error(`${pointers.length} 个文件仍是 LFS 指针，二进制未落地`);
  }
}

// 把 src 中目标缺失的文件补进 dst，已存在的同名文件一律保持原样。
function mergeMissing(srcDir, dstDir) {
  let copied = 0;
  mkdirSync(dstDir, { recursive: true });
  for (const entry of readdirSync(srcDir, { withFileTypes: true })) {
    if (entry.name === ".git" || entry.name === ".gitignore" || entry.name === ".gitattributes") {
      continue;
    }
    const srcPath = join(srcDir, entry.name);
    const dstPath = join(dstDir, entry.name);
    if (entry.isDirectory()) {
      copied += mergeMissing(srcPath, dstPath);
    } else if (!existsSync(dstPath)) {
      copyFileSync(srcPath, dstPath);
      copied++;
    }
  }
  return copied;
}

// 依次尝试各源，成功一个即整目录顶替目标。全失败返回 false，旧 target 原封不动。
function refetchAll() {
  for (const [name, url] of SOURCES) {
    try {
      fetchInto(tmpDir, name, url);
      swapIntoTarget(tmpDir); // rename 后 tmpDir 即消失
      writeMarker(name);
      log(`✅ ${name} 获取完成，工作树无指针残留`);
      return true;
    } catch (err) {
      log(`⚠ ${name} 获取失败：${err.message ?? err}`);
      rmSync(tmpDir, { recursive: true, force: true });
    }
  }
  return false;
}

// 目标不是 git 仓库时，从数据仓库补齐缺失的默认素材，本地已有内容不动。
function mergeIntoExisting() {
  for (const [name, url] of SOURCES) {
    try {
      fetchInto(tmpDir, name, url);
      const copied = mergeMissing(tmpDir, target);
      writeMarker(name);
      rmSync(tmpDir, { recursive: true, force: true });
      log(`✅ ${name} 补齐完成，新增 ${copied} 个缺失文件，本地已有素材保持不变`);
      return true;
    } catch (err) {
      log(`⚠ ${name} 获取失败：${err.message ?? err}`);
      rmSync(tmpDir, { recursive: true, force: true });
    }
  }
  return false;
}

// 工作树是否有未提交的已跟踪改动（不含 untracked）。检查失败按无改动处理，
// 让后续的 pull / 重拉路径照常接管损坏仓库。
function hasTrackedChanges() {
  try {
    return (
      execSync(`git -C "${target}" status --porcelain --untracked-files=no`, {
        encoding: "utf8",
      }).trim() !== ""
    );
  } catch {
    return false;
  }
}

function hasUntracked() {
  try {
    return (
      execSync(`git -C "${target}" ls-files --others --exclude-standard`, {
        encoding: "utf8",
      }).trim() !== ""
    );
  } catch {
    return false;
  }
}

// 目标已是 git 仓库：有本地改动则保留跳过；干净才增量 pull；
// pull 失败且无未跟踪新文件时才删除重拉，确保不覆盖开发者成果。
function updateExistingRepo() {
  if (hasTrackedChanges()) {
    console.warn(
      `[game-data] ⚠ data/game_data 存在未提交的本地修改，跳过更新并原样保留。` +
        `需要恢复自动更新时，先在该仓库 commit 或 checkout -- 还原改动。`,
    );
    return isDataUsable();
  }
  log("目标已是 git 仓库，尝试增量 git pull ...");
  try {
    execSync(`git -C "${target}" pull`, { stdio: "inherit" });
    execSync(`git -C "${target}" lfs pull`, { stdio: "inherit" });
    const pointers = findPointers(target);
    if (pointers.length) {
      throw new Error(`${pointers.length} 个文件仍是 LFS 指针`);
    }
    writeMarker("git pull");
    log("✅ 增量更新完成");
    return true;
  } catch (err) {
    if (hasUntracked()) {
      console.warn(
        `[game-data] ⚠ 增量更新失败（${err.message ?? err}），` +
          `且 game_data 含未跟踪的新文件，为不丢失本地内容不做重拉，请手动处理该仓库。`,
      );
      return isDataUsable();
    }
    log(`⚠ 增量更新失败（${err.message ?? err}），转全新重拉`);
    return refetchAll();
  }
}

// 收尾：失败按模式给出可操作提示；--ensure 下素材仍不完整也视为失败。
function finish(ok, prefix) {
  if (!ok) return fail(prefix);
  if (ensure && !isDataUsable()) return fail("素材补齐后仍不可用");
  return 0;
}

function fail(prefix) {
  if (ensure) {
    console.error(
      `[game-data] ❌ ${prefix}，默认素材不完整，已中止启动。` +
        `联网后重跑 pnpm tauri dev；仅调试前端可置 LINGCHAT_DATA_SKIP=1 跳过素材检查。`,
    );
    return 1;
  }
  if (isDataUsable()) {
    console.warn(`[game-data] ⚠ ${prefix}，保留现有 data/game_data 继续。`);
    return 0;
  }
  console.error(
    `[game-data] ❌ ${prefix}，data/game_data 没有可用的默认素材。` +
      `联网后重跑 pnpm game-data 补全；仅打包链路验证可置 LINGCHAT_DATA_SKIP=1 空跑。`,
  );
  return 1;
}

function main() {
  if (skip) {
    mkdirSync(target, { recursive: true });
    log("LINGCHAT_DATA_SKIP 已置位，跳过下载，data/game_data 仅留空目录（不联网）");
    return 0;
  }
  if (ensure && mobile) {
    log("移动端开发包使用 data.7z 素材，跳过仓库内默认素材检查");
    return 0;
  }
  if (ensure && isReady()) {
    log("默认素材已就绪，跳过联网检查");
    return 0;
  }
  if (ensure) {
    log("默认素材不完整，开始补齐 ...");
  }

  if (isGitRepo(target)) {
    return finish(updateExistingRepo(), "增量更新失败");
  }
  if (existsSync(target) && !force) {
    return finish(mergeIntoExisting(), "素材补齐失败");
  }
  if (existsSync(target)) {
    log("目标存在但非 git 仓库，按 --force 重建覆盖");
  }
  return finish(refetchAll(), "素材拉取失败");
}

process.exit(main());
