// Android 构建需要 cdylib 产物（jniLibs 引用 libling_chat_lib.so），桌面端默认只保留 rlib。
// 临时把 cdylib 加进 src-tauri/Cargo.toml 的 [lib] crate-type，命令结束（含失败与中断）后恢复。
// 用法：node scripts/with-android-cdylib.mjs <command> [args...]
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const manifestPath = path.join(root, "src-tauri", "Cargo.toml");
const desktopTypes = 'crate-type = ["rlib"]';
const androidTypes = 'crate-type = ["cdylib", "rlib"]';
const manifest = fs.readFileSync(manifestPath, "utf8");

if (!manifest.includes(androidTypes)) {
  if (!manifest.includes(desktopTypes)) {
    throw new Error(`Unexpected [lib] crate-type in ${manifestPath}`);
  }
  fs.writeFileSync(manifestPath, manifest.replace(desktopTypes, androidTypes));
}

let restored = false;
function restore() {
  if (restored) return;
  restored = true;
  fs.writeFileSync(manifestPath, manifest);
}
process.on("exit", restore);
for (const sig of ["SIGINT", "SIGTERM", "SIGHUP"]) {
  process.on(sig, () => {
    restore();
    process.exit(130);
  });
}

const [command, ...args] = process.argv.slice(2);
if (!command) {
  console.error("usage: node scripts/with-android-cdylib.mjs <command> [args...]");
  process.exit(1);
}

const child = spawn(command, args, {
  stdio: "inherit",
  shell: process.platform === "win32",
});
child.on("error", (error) => {
  restore();
  console.error(error);
  process.exit(1);
});
child.on("exit", (code, signal) => {
  restore();
  if (signal) {
    process.kill(process.pid, signal);
  } else {
    process.exit(code ?? 1);
  }
});
