/**
 * 桌面端构建前脚本：准备干净的默认资源目录。
 *
 * 通过 `git ls-files data/` 获取 git 跟踪的文件，仅将这些文件复制到
 * src-tauri/.bundled_resources/ 供 Tauri bundle.resources 打包。
 * 这天然尊重 .gitignore —— 被忽略的文件（截图/语音/未发布角色等）不会进入安装包。
 * game_data 例外：它在独立仓库 LingChat-data，由 prepare-game-data.mjs 先拉到
 * data/game_data（不在 git 索引内），此处从磁盘整体复制并排除 .git。
 *
 * 用法:
 *   node scripts/prepare-desktop-resources.mjs
 *
 * 由 tauri.conf.json 的 beforeDevCommand / beforeBuildCommand 自动调用。
 * 生成完成后在 staging 根目录写入 .prepare-stamp 记录输入指纹，
 * 输入无变化时直接跳过重建，避免每次启动 dev 都全量复制。
 */

import { createHash } from "node:crypto";
import { execSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  copyFileSync,
  rmSync,
  renameSync,
  readdirSync,
  statSync,
  writeFileSync,
  readFileSync,
} from "node:fs";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const projectRoot = resolve(__dirname, "..");
const srcTauri = join(projectRoot, "src-tauri");
const stagingDir = join(srcTauri, ".bundled_resources");
const stampPath = join(stagingDir, ".prepare-stamp");

// 移动端（android/ios）：默认资源全部走 data.7z（见 prepare-bundled-resources.mjs），
// 桌面端 .official 资源不进入移动端包体。但仍需生成空占位目录与空 manifest，
// 否则 tauri-cli 的 inject_resources 在移动端构建时因 bundle.resources 源缺失而报错。
const isMobile = ["android", "ios"].includes(process.env.TAURI_ENV_PLATFORM);

// ─── 获取 git 跟踪的 data/ 文件 ─────────────────────────────

let gitFiles = [];
try {
  const output = execSync("git -c core.quotepath=false ls-files data/", {
    cwd: projectRoot,
    encoding: "utf-8",
  });
  gitFiles = output
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
} catch (err) {
  console.error("❌ 无法运行 git ls-files");
  process.exit(1);
}

console.log(`📋 git 跟踪了 ${gitFiles.length} 个文件（data/ 下）`);

// ─── 输入指纹：无变化则跳过重建 ─────────────────────────────

const fingerprint = computeFingerprint(gitFiles);
if (existsSync(stampPath) && readFileSync(stampPath, "utf-8").trim() === fingerprint) {
  console.log("♻️ 资源未变化，跳过准备");
  process.exit(0);
}

// ─── 清理旧的 staging 目录 ──────────────────────────────────

if (existsSync(stagingDir)) {
  try {
    rmSync(stagingDir, { recursive: true });
  } catch {
    // safe-delete may block bulk deletion; rename old dir as fallback
    renameSync(stagingDir, stagingDir + "_old_" + Date.now());
  }
}
mkdirSync(stagingDir, { recursive: true });

// ─── 分类文件 ───────────────────────────────────────────────

/** 需要跳过的文件（占位符、训练数据等） */
const SKIP_PATTERNS = [
  ".gitkeep",
  "model.onnx.data", // 391MB 训练数据，运行时不需要
];

/** third_party 与 game_data 不通过 git ls-files（各自被 .gitignore 排除），直接从磁盘复制 */

const trackedFiles = [];

for (const relPath of gitFiles) {
  // 去掉 "data/" 前缀
  const subPath = relPath.slice("data/".length);
  if (!subPath) continue;

  // 跳过 third_party（单独从磁盘复制）和占位文件
  if (subPath.startsWith("third_party/")) continue;

  const fileName = subPath.split("/").pop();
  if (SKIP_PATTERNS.includes(fileName) || SKIP_PATTERNS.includes(subPath)) {
    console.log(`  ⏭ 跳过: ${subPath}`);
    continue;
  }

  trackedFiles.push(subPath);
}

console.log(`   git 跟踪资源: ${trackedFiles.length} 个文件`);

// ─── 复制 git 跟踪的资源（skills / plugins） ─────────────────

let trackedCount = 0;
if (isMobile) {
  // 移动端：game_data / skills 已打包进 data.7z，这里只创建空占位目录，
  // 满足 tauri-cli inject_resources 对 bundle.resources 源路径的校验。
  mkdirSync(join(stagingDir, "game_data"), { recursive: true });
  mkdirSync(join(stagingDir, "skills"), { recursive: true });
} else {
  for (const subPath of trackedFiles) {
    const src = join(projectRoot, "data", subPath);
    const dst = join(stagingDir, subPath);

    if (!existsSync(src)) {
      console.warn(`  ⚠ 文件不存在: ${subPath}`);
      continue;
    }

    mkdirSync(dirname(dst), { recursive: true });
    copyFileSync(src, dst);
    trackedCount++;
  }
}
console.log(`✅ 已复制 ${trackedCount} 个 git 跟踪资源文件`);

// ─── 复制 game_data（来自独立数据仓库，见 prepare-game-data.mjs） ───
//
// game_data 不在本仓库索引内，由 scripts/prepare-game-data.mjs 预先 clone 到
// data/game_data，是 git 仓库（含 .git 与 LFS 缓存），复制时必须排除 .git，
// 否则 50MB+ 的对象缓存会整份打进安装包。

const gameDataSrc = join(projectRoot, "data", "game_data");
const gameDataDst = join(stagingDir, "game_data");
// 只有显式空跑（CI 验证打包链路）才允许缺默认素材，其余情况宁可中断也不出残缺包。
const skipData = ["1", "true", "yes"].includes(
  (process.env.LINGCHAT_DATA_SKIP || "").toLowerCase(),
);

let gameDataCount = 0;
if (!isMobile) {
  const hasCharacters =
    existsSync(join(gameDataSrc, "characters")) &&
    readdirSync(join(gameDataSrc, "characters")).length > 0;
  if (!hasCharacters) {
    if (!skipData) {
      console.error(
        `❌ data/game_data 缺少默认角色/剧本，已中断资源准备。` +
          `请先运行 pnpm game-data 补全；仅验证打包链路时可置 LINGCHAT_DATA_SKIP=1 空跑。`,
      );
      process.exit(1);
    }
    console.warn(`⚠ LINGCHAT_DATA_SKIP 已置位，本包不含默认角色/剧本`);
    // 仍需建空占位目录：tauri_build 编译期校验 bundle.resources 源路径必须存在。
    mkdirSync(gameDataDst, { recursive: true });
  } else {
    copyDirRecursive(gameDataSrc, gameDataDst);
    gameDataCount = countFiles(gameDataDst);
  }
}
console.log(`✅ 已复制 ${gameDataCount} 个 game_data 文件`);

// ─── 复制 third_party 文件（移动端由 data.zip 提供，不额外复制） ───
//
// third_party 中的文件（如 model.onnx）被 .gitignore 的 *.onnx 规则排除，
// git ls-files 不会返回它们。因此直接从磁盘复制整个目录。
// 移动端（android/ios）下 third_party 已打包在 data.zip 中，跳过以避免
// bundle.resources 在 assets 中产生重复副本。

// isMobile 已在文件顶部定义（TAURI_ENV_PLATFORM 在 beforeBuildCommand 阶段可用）

const thirdPartySrc = join(projectRoot, "data", "third_party");
const thirdPartyDst = join(stagingDir, "third_party");

let thirdPartyCount = 0;
if (isMobile) {
  // 移动端：third_party 由 data.zip 提供，不需要 bundle.resources 额外复制
  // 但 Tauri 构建会校验 bundle.resources 的源路径是否存在，故创建空目录占位
  mkdirSync(thirdPartyDst, { recursive: true });
} else if (existsSync(thirdPartySrc)) {
  copyDirRecursive(thirdPartySrc, thirdPartyDst);
  thirdPartyCount = countFiles(thirdPartyDst);
}
console.log(`✅ 已复制 ${thirdPartyCount} 个 third_party 文件`);

// ─── 生成 data_manifest.json (仅 game_data) ─────────────────

const dataVersion = parseInt(process.env.DATA_VERSION, 10) || 1;

function sha256Hex(filePath) {
  const buf = readFileSync(filePath);
  return createHash("sha256").update(buf).digest("hex");
}

const manifest = {
  data_version: dataVersion,
  files: {},
};

// 遍历 staging dir 的 game_data 生成 checksum
function walkForManifest(baseDir, relDir, files) {
  const dir = join(baseDir, relDir);
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir)) {
    const fullPath = join(dir, entry);
    const relPath = relDir ? `${relDir}/${entry}` : entry;
    if (statSync(fullPath).isDirectory()) {
      walkForManifest(baseDir, relPath, files);
    } else {
      files[relPath] = {
        sha256: sha256Hex(fullPath),
        size: statSync(fullPath).size,
      };
    }
  }
}

walkForManifest(stagingDir, "game_data", manifest.files);
walkForManifest(stagingDir, "skills", manifest.files);

const sortedKeys = Object.keys(manifest.files).sort();
const sortedFiles = {};
for (const key of sortedKeys) {
  sortedFiles[key] = manifest.files[key];
}
manifest.files = sortedFiles;

// 写入 staging dir（供 Tauri 打包进 .official/）
const manifestPath = join(stagingDir, "data_manifest.json");
writeFileSync(manifestPath, JSON.stringify(manifest, null, 2), "utf-8");
console.log(
  `📄 已生成 data_manifest.json (data_version=${dataVersion}, ${Object.keys(manifest.files).length} 个文件)`,
);

// 同时写入项目根目录（供 generate-data-manifest 兼容）
const projectManifestPath = join(projectRoot, "data", "data_manifest.json");
writeFileSync(projectManifestPath, JSON.stringify(manifest, null, 2), "utf-8");

const totalSize = Object.values(manifest.files).reduce((sum, f) => sum + f.size, 0);
const sizeMB = (totalSize / (1024 * 1024)).toFixed(1);
console.log(`   总大小: ${sizeMB} MB`);
writeFileSync(stampPath, fingerprint, "utf-8");
console.log("✅ 桌面端资源准备完成");

// ─── 辅助函数 ────────────────────────────────────────────────

/**
 * 汇总所有会影响 staging 产物的输入：脚本自身、tauri 配置、环境变量、
 * 每个被跟踪的 data 文件（大小与修改时间）、third_party 与 game_data 磁盘内容。
 * 任一项变化都会让指纹不同，从而触发重建。
 */
function computeFingerprint(files) {
  const hash = createHash("sha256");
  updateHashWithStat(hash, fileURLToPath(import.meta.url));
  updateHashWithStat(hash, join(srcTauri, "tauri.conf.json"));
  hash.update(`platform|${process.env.TAURI_ENV_PLATFORM ?? ""}\n`);
  hash.update(`dataVersion|${process.env.DATA_VERSION ?? ""}\n`);
  hash.update(`skipData|${process.env.LINGCHAT_DATA_SKIP ?? ""}\n`);
  for (const relPath of files) {
    updateHashWithStat(hash, join(projectRoot, relPath));
  }
  updateHashWithTreeStats(hash, join(projectRoot, "data", "third_party"));
  // game_data 来自外部数据仓库，其内容变化（重新 clone / pull、开发者本地修改）
  // 同样会改变 staging 产物，必须纳入指纹；.git 不进包，跳过以免白扫 50MB 缓存。
  updateHashWithTreeStats(hash, join(projectRoot, "data", "game_data"), (e) => e === ".git");
  return hash.digest("hex");
}

function updateHashWithStat(hash, filePath) {
  try {
    const st = statSync(filePath);
    hash.update(`${filePath}|${st.size}|${st.mtimeMs}\n`);
  } catch {
    hash.update(`${filePath}|missing\n`);
  }
}

/**
 * 递归把目录内每个文件的 size/mtime 计入指纹，skip 命中的条目整体跳过。
 * 每层排序后再遍历，避免 readdir 顺序在不同文件系统上造成指纹抖动。
 */
function updateHashWithTreeStats(hash, dir, skip = () => false) {
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir).sort()) {
    if (skip(entry)) continue;
    const fullPath = join(dir, entry);
    if (statSync(fullPath).isDirectory()) {
      updateHashWithTreeStats(hash, fullPath);
    } else {
      updateHashWithStat(hash, fullPath);
    }
  }
}

function copyDirRecursive(src, dst) {
  mkdirSync(dst, { recursive: true });
  for (const entry of readdirSync(src)) {
    // game_data 是外部 clone 的 git 仓库，git 元数据不进安装包
    if (entry === ".git" || entry === ".gitignore" || entry === ".gitattributes") continue;
    const srcPath = join(src, entry);
    const dstPath = join(dst, entry);
    if (statSync(srcPath).isDirectory()) {
      copyDirRecursive(srcPath, dstPath);
    } else {
      copyFileSync(srcPath, dstPath);
    }
  }
}

function countFiles(dir) {
  let count = 0;
  if (!existsSync(dir)) return count;
  for (const entry of readdirSync(dir)) {
    const fullPath = join(dir, entry);
    if (statSync(fullPath).isDirectory()) {
      count += countFiles(fullPath);
    } else {
      count++;
    }
  }
  return count;
}
