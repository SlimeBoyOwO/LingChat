/**
 * 从构建产物生成 latest.json（tauri 自动更新清单）。
 *
 * 平台以 .sig 签名文件为准动态收集：只有 tauri 签过名的产物才能被更新器安装。
 *   - Windows: *_x64-setup.exe(.sig) / *_aarch64-setup.exe(.sig) → windows-x86_64 / windows-aarch64
 *   - Linux:   *.AppImage(.sig) → linux-x86_64 / linux-aarch64（deb/rpm 不参与更新）
 *   - macOS:   *.app.tar.gz(.sig) → darwin-*（当前 targets 未产出，故不出现）
 * 产物按文件名平铺到版本目录，URL 只拼文件名。
 *
 * 用法:
 *   node scripts/generate-latest-json.mjs <version> [notes] [选项]
 *
 * 选项:
 *   --bundle-dir <dir>   安装包所在目录（递归扫描），默认 target/release/bundle/nsis
 *   --url-prefix <url>   安装包下载前缀（不含文件名）。默认 GitHub Release 直链
 *
 * 示例:
 *   node scripts/generate-latest-json.mjs 0.4.7
 *   node scripts/generate-latest-json.mjs 0.4.7 "修复若干bug" \
 *     --bundle-dir artifacts/builds \
 *     --url-prefix "https://www.modelscope.cn/models/xxx/yyy/resolve/master/v0.4.7"
 *
 * 输出: <bundle-dir>/../latest.json
 */

import { readFileSync, writeFileSync, existsSync, readdirSync, statSync } from "node:fs";
import { join, dirname, relative, sep, basename } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const projectRoot = join(__dirname, "..");

const argv = process.argv.slice(2);
const flags = {};
const positional = [];
for (let i = 0; i < argv.length; i++) {
  if (argv[i].startsWith("--")) {
    flags[argv[i].slice(2)] = argv[++i];
  } else {
    positional.push(argv[i]);
  }
}

const version = positional[0];
const notes = positional[1] || "";

if (!version) {
  console.error("用法: node scripts/generate-latest-json.mjs <version> [notes] [选项]");
  process.exit(1);
}

const bundleDir = flags["bundle-dir"] || join(projectRoot, "target", "release", "bundle", "nsis");
// 不传 --url-prefix 时回落到 GitHub Release 直链，保持原有本地发版行为
const urlPrefix =
  flags["url-prefix"] ||
  `https://github.com/SlimeBoyOwO/LingChat/releases/download/v${version}`;

const files = existsSync(bundleDir) ? readdirRecursive(bundleDir) : [];

// 把签名文件映射到 tauri 平台键（OS-ARCH）。arch 词表按文件名里的标记判定。
function platformKeyOf(name) {
  const lower = name.toLowerCase();
  let os = null;
  if (/-setup\.exe$/.test(lower)) os = "windows";
  else if (/\.appimage$/.test(lower)) os = "linux";
  else if (/\.app\.tar\.gz$/.test(lower)) os = "darwin";
  if (!os) return null;
  let arch = "x86_64";
  if (/(aarch64|arm64)/.test(lower)) arch = "aarch64";
  return `${os}-${arch}`;
}

const platforms = {};
for (const sigRel of files) {
  if (!sigRel.endsWith(".sig")) continue;
  // 去掉尾部 .sig 得到安装包相对路径
  const artifactRel = sigRel.slice(0, -".sig".length);
  const key = platformKeyOf(basename(artifactRel));
  if (!key) continue;
  if (platforms[key]) {
    console.error(`⚠ 平台 ${key} 出现多个签名产物，跳过后者 ${basename(artifactRel)}`);
    continue;
  }
  const signature = readFileSync(join(bundleDir, sigRel), "utf-8").trim();
  // 产物文件名平铺到版本目录，URL 只用文件名
  platforms[key] = {
    url: `${urlPrefix}/${basename(artifactRel)}`,
    signature,
  };
}

if (Object.keys(platforms).length === 0) {
  console.error(`❌ 在 ${bundleDir} 找不到任何带 .sig 的可更新产物`);
  process.exit(1);
}

const latestJson = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms,
};

const outPath = join(bundleDir, "..", "latest.json");
writeFileSync(outPath, JSON.stringify(latestJson, null, 2), "utf-8");
console.log(`✅ latest.json 已生成: ${outPath}`);
console.log(`   version: ${latestJson.version}`);
for (const [k, v] of Object.entries(platforms)) {
  console.log(`   ${k}: ${v.url}`);
}

// 返回相对 bundle-dir 的路径（posix 风格），供读取签名文件复用
function readdirRecursive(dir, base = dir) {
  const results = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) {
      results.push(...readdirRecursive(full, base));
    } else {
      results.push(relative(base, full).split(sep).join("/"));
    }
  }
  return results;
}
