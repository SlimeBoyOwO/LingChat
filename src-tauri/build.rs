fn main() {
    stage_directml_dll();
    specify_linux_runtime_lib_path();
    if std::env::var("TARGET").as_deref() == Ok("aarch64-apple-darwin") {
        // CoreML 的预编译对象使用 Clang 运行库中的 __isPlatformVersionAtLeast。
        println!("cargo:rustc-link-arg=-fapple-link-rtlib");
    }
    tauri_build::build();
}

/// Windows 上把 DirectML.dll 落到 `binaries/`，供 `tauri.windows.conf.json` 的
/// `bundle.resources` 打进安装包。
///
/// 为何在这里做而不是靠 bundle 前脚本：tauri-build 在 `build.rs` 阶段就校验
/// `resources` 声明的路径是否存在，早于 `beforeBundleCommand`；CI 全新 runner 上
/// 后者还没机会落文件就会编译失败。
///
/// onnxruntime 走 pyke 预编译包时是静态链接（`onnxruntime.lib` 已并入 exe），无需随包；
/// 只有 DirectML 后端仍要在运行期动态加载 `DirectML.dll`。它躺在 ort-sys 下载的缓存里
/// （`%LOCALAPPDATA%\ort.pyke.io\dfbin\<triple>\<hash>\`），本函数取最新一份复制过来。
/// 依赖关系保证 ort-sys 的 build script 先于本 crate 执行，缓存此时必然就位。
fn stage_directml_dll() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let local_appdata = match std::env::var("LOCALAPPDATA") {
        Ok(v) => std::path::PathBuf::from(v),
        Err(_) => return,
    };
    let cache_root = local_appdata.join("ort.pyke.io").join("dfbin");

    let mut newest: Option<(std::path::PathBuf, std::time::SystemTime)> = None;
    let mut stack = vec![cache_root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n == "DirectML.dll") {
                let Ok(mtime) = entry
                    .metadata()
                    .map(|m| m.modified().unwrap_or(std::time::UNIX_EPOCH))
                else {
                    continue;
                };
                if newest.as_ref().is_none_or(|(_, t)| mtime > *t) {
                    newest = Some((path, mtime));
                }
            }
        }
    }

    let Some(src) = newest.map(|(p, _)| p) else {
        println!("cargo:warning=未在 ort 缓存中找到 DirectML.dll，跳过随包分发（推理将回落 CPU）");
        return;
    };

    let binaries_dir =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("binaries");
    let _ = std::fs::create_dir_all(&binaries_dir);
    match std::fs::copy(&src, binaries_dir.join("DirectML.dll")) {
        Ok(_) => println!("cargo:warning=DirectML.dll 已就位: {}", src.display()),
        Err(e) => println!("cargo:warning=复制 DirectML.dll 失败: {e}"),
    }
}

/// Linux 上 ort 的 webgpu 后端把 Dawn 以动态库形式提供（`libwebgpu_dawn.so`，
/// 无法静态链接），但链接产物不带 RUNPATH，运行期只能靠系统默认搜索路径，
/// 于是「exe 旁边有库」和「安装在资源目录里」两种形态都加载失败。
///
/// 这里给可执行文件写入三条搜索路径：
/// - `$ORIGIN`：开发态与便携态，库与 exe 同目录（ort 的 copy-dylibs 会放在这里）
/// - `$ORIGIN/../lib`：AppImage 的 usr/lib（linuxdeploy 收集的依赖库在此）
/// - `$ORIGIN/../lib/LingChat/lib`：deb 安装态，库随资源落到 /usr/lib/LingChat/lib
///
/// 只作用于 bin target，不影响依赖 rlib；目录不存在时动态加载器会静默跳过。
fn specify_linux_runtime_lib_path() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    for rpath in ["$ORIGIN", "$ORIGIN/../lib", "$ORIGIN/../lib/LingChat/lib"] {
        println!("cargo:rustc-link-arg-bins=-Wl,-rpath,{rpath}");
    }
}
