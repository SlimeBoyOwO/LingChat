#!/usr/bin/env node
/**
 * 构建前准备默认游戏素材：确保 data/game_data 是从 LingChat-data 数据仓库
 * 获取好的真实文件（含 git-lfs 二进制）。素材与引擎分仓维护，本脚本把外部
 * 素材落到引擎约定的 data/game_data 位置，供后续打包脚本按磁盘文件复制。
 *
 * 获取规则：
 *   - 目标已是 git 仓库且工作树干净：增量 git pull；pull 失败且无未跟踪新文件才转全新重拉。
 *   - 目标已是 git 仓库但有未提交改动：保留本地修改，跳过更新只 warn。
 *   - 目标不存在：直接重拉。
 *   - 目标存在但不是 git 仓库：视为本地数据，拒绝覆盖，除非显式 --force。
 * 重拉一律先 clone 到 <target>.tmp 并校验无 LFS 指针，确认拿到完整数据后才
 * 顶替旧目录；任一步失败都不碰目标，旧数据原地保留，无需额外备份。
 * 两个源（魔搭优先、GitHub 回退）全失败也不中断构建：有旧数据则保留旧数据，
 * 什么都没有则 warn 后以空目录继续，联网后重跑本脚本即可补全。
 *
 * 用法：
 *   node scripts/prepare-game-data.mjs [--force]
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
} from "node:fs";
import { join, resolve, dirname, relative } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const projectRoot = resolve(__dirname, "..");

const target = process.env.LINGCHAT_DATA_DIR || join(projectRoot, "data", "game_data");
// 先拉到临时目录，验证完整后再顶替目标，避免拉取失败破坏现有数据。
const tmpDir = `${target}.tmp`;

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

// 依次尝试各源，成功一个即顶替目标并返回。全失败不抛错，旧 target 原封不动。
function refetchAll() {
  for (const [name, url] of SOURCES) {
    try {
      fetchInto(tmpDir, name, url);
      swapIntoTarget(tmpDir); // rename 后 tmpDir 即消失
      log(`✅ ${name} 获取完成，工作树无指针残留`);
      return;
    } catch (err) {
      log(`⚠ ${name} 获取失败：${err.message ?? err}`);
      rmSync(tmpDir, { recursive: true, force: true });
    }
  }
  // 走到这里两源全挂，且从未碰过 target。
  if (existsSync(target) && readdirSync(target).length > 0) {
    console.warn(
      `[game-data] ⚠ 魔搭镜像与 GitHub 均拉取失败，保留现有 data/game_data 继续构建。`,
    );
  } else {
    console.warn(
      `[game-data] ⚠ 魔搭镜像与 GitHub 均拉取失败，data/game_data 为空，` +
        `构建产物将缺少默认角色/剧本；联网后重跑本脚本即可补全。`,
    );
  }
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
    return;
  }
  log("目标已是 git 仓库，尝试增量 git pull ...");
  try {
    execSync(`git -C "${target}" pull`, { stdio: "inherit" });
    execSync(`git -C "${target}" lfs pull`, { stdio: "inherit" });
    const pointers = findPointers(target);
    if (pointers.length) {
      throw new Error(`${pointers.length} 个文件仍是 LFS 指针`);
    }
    log("✅ 增量更新完成");
  } catch (err) {
    if (hasUntracked()) {
      console.warn(
        `[game-data] ⚠ 增量更新失败（${err.message ?? err}），` +
          `且 game_data 含未跟踪的新文件，为不丢失本地内容不做重拉，请手动处理该仓库。`,
      );
      return;
    }
    log(`⚠ 增量更新失败（${err.message ?? err}），转全新重拉`);
    refetchAll();
  }
}

function main() {
  if (skip) {
    mkdirSync(target, { recursive: true });
    log("LINGCHAT_DATA_SKIP 已置位，跳过下载，data/game_data 仅留空目录（不联网）");
    return;
  }
  if (isGitRepo(target)) {
    updateExistingRepo();
  } else if (existsSync(target)) {
    if (!force) {
      console.error(
        `[game-data] ❌ ${relative(projectRoot, target)} 已存在但不是 git 仓库，` +
          `可能含未推送的本地素材，拒绝覆盖。确认无误后加 --force 重新拉取。`,
      );
      process.exit(1);
    }
    log("目标存在但非 git 仓库，按 --force 重拉覆盖");
    refetchAll();
  } else {
    refetchAll();
  }
}

main();
