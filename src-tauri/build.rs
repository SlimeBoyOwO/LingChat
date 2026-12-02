fn main() {
    stage_windows_runtime_dlls();
    link_macos_compiler_rt();
    specify_linux_runtime_lib_path();
    tauri_build::build();
}

/// macOS release 构建开启 LTO 后，std 以弱符号导出的 `__isPlatformVersionAtLeast`
/// 会被丢掉；ort 的 CoreML 预编译目标文件仍引用它，链接时报未定义符号。
/// 这里补链 clang 自带的 libclang_rt.osx.a，与 ort rc.13 的链接行为一致。
/// 用 rustc-link-arg 覆盖本包全部最终链接产物（bin 与 cdylib），静态库成员按需拉取，
/// 不会与 compiler_builtins 重复定义。
fn link_macos_compiler_rt() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    // CC 可能带前缀命令（如 "ccache clang"），逐个候选试出能报告资源目录的编译器。
    let mut candidates: Vec<String> = std::env::var("CC")
        .map(|cc| cc.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default();
    candidates.extend(["clang", "cc"].map(str::to_owned));
    let archive = candidates.iter().find_map(|clang| {
        let out = std::process::Command::new(clang)
            .arg("--print-resource-dir")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let resource = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let archive = std::path::Path::new(&resource)
            .join("lib")
            .join("darwin")
            .join("libclang_rt.osx.a");
        archive.exists().then_some(archive)
    });
    match archive {
        Some(archive) => println!("cargo:rustc-link-arg={}", archive.display()),
        None => println!("cargo:warning=找不到 libclang_rt.osx.a，macOS 上开启 LTO 可能链接失败"),
    }
}

/// Windows 上把依赖 crate 的 copy-dylibs / shared 逻辑放到 `target[/<triple>]/{profile}`
/// 的运行时 dll（ort 的 onnxruntime.dll、DirectML.dll，sherpa 的
/// sherpa-onnx-c-api.dll 等）复制到 `binaries/`，供 tauri bundle 的 resources
/// 映射打包进安装包。
///
/// 开发/CI（`tauri build --no-bundle`）直接从 `target[/<triple>]/{profile}` 取 dll，
/// 不依赖此步；只有本地带 bundle 的打包需要 `binaries/` 里就位。该目录已被 .gitignore 忽略。
fn stage_windows_runtime_dlls() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(out_dir) = std::env::var("OUT_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".into());
    // OUT_DIR 形如 target[/<triple>]/<profile>/build/<pkg>-<hash>/out，向上找 profile 目录，
    // 自定义 profile 目录名与 PROFILE 不一致时退回固定层级。
    let Some(profile_dir) = out_dir
        .ancestors()
        .find(|path| path.file_name().and_then(|name| name.to_str()) == Some(profile.as_str()))
        .or_else(|| out_dir.ancestors().nth(3))
    else {
        return;
    };
    let binaries_dir =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("binaries");
    let Ok(entries) = std::fs::read_dir(profile_dir) else {
        return;
    };
    let _ = std::fs::create_dir_all(&binaries_dir);
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("dll") {
            continue;
        }
        let _ = std::fs::copy(&path, binaries_dir.join(entry.file_name()));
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
