//! 插件自带 wasm 组件的加载与调用：Engine、Store、句柄表、限额与超时。
//!
//! `start` 编译插件目录里的一个组件、建 Store 并实例化，返回句柄；句柄只在本条插件
//! 脚本线程内有效（脚本跑完线程退出，实例随之释放）。导出函数按名动态查找，约定签名
//! `(string) -> string`，入参与返回都是 JSON 文本。
//!
//! 这里刻意不借用 `host_api::runtime()`：那条 runtime 只有 2 个 worker，被 wasm 长期占用
//! 会让所有插件的 `call_tool` / `http_get` 排队卡死。WASI 同步绑定自带 tokio runtime
//! （`wasmtime_wasi::runtime::in_tokio` 在无线程内 runtime 时用 crate 自己的静态 runtime），
//! 本路径正是靠它驱动 wasi:http。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::Manager as _;
use wasmtime::component::{Component, HasSelf, Instance, Linker, ResourceTable};
use wasmtime::{Config, Engine, ResourceLimiter, Store, Trap};
use wasmtime_wasi::cli::{IsTerminal, StdoutStream, WasiCli, WasiCliView as _};
use wasmtime_wasi::{I32Exit, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::{WasiHttpCtx, WasiHttpCtxView, WasiHttpView};
use wasmtime_wasi_io::poll::Pollable;
use wasmtime_wasi_io::streams::{OutputStream, StreamResult};
use wasmtime_wasi_io::{async_trait, bytes::Bytes};

use crate::host_api::{SessionLog, assets, current_session_log, script};

wasmtime::component::bindgen!({
    path: "wit",
    world: "plugin-host",
    with: {
        "wasi:cli": wasmtime_wasi::p2::bindings::sync::cli,
        "wasi:clocks": wasmtime_wasi::p2::bindings::sync::clocks,
        "wasi:random": wasmtime_wasi::p2::bindings::sync::random,
        "wasi:io": wasmtime_wasi::p2::bindings::sync::io,
        "wasi:http": wasmtime_wasi_http::p2::bindings::sync::http,
    },
});

/// epoch 心跳周期，`set_epoch_deadline` 以 tick 计，超时换算依赖它。
const EPOCH_TICK_MS: u64 = 20;

const DEFAULT_TIMEOUT_MS: u64 = 60_000;
const MAX_TIMEOUT_MS: u64 = 300_000;

const DEFAULT_MEMORY_LIMIT_MB: u64 = 256;
const MAX_MEMORY_LIMIT_MB: u64 = 1024;

/// 单次 `assets.read-at` 的字节上限，也是日志流的写入许可。
const MAX_CHUNK_LEN: usize = 1024 * 1024;

static ENGINE: OnceLock<Option<Engine>> = OnceLock::new();

/// 全局 Engine（开 epoch 中断）与常驻心跳线程。
fn engine() -> Result<&'static Engine, String> {
    let slot = ENGINE.get_or_init(|| {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let Ok(engine) = Engine::new(&config) else {
            tracing::error!("构建 wasm 引擎失败");
            return None;
        };
        let weak = engine.weak();
        if std::thread::Builder::new()
            .name("plugin-wasm-ticker".to_string())
            .spawn(move || {
                loop {
                    let Some(engine) = weak.upgrade() else { break };
                    std::thread::sleep(Duration::from_millis(EPOCH_TICK_MS));
                    engine.increment_epoch();
                }
            })
            .is_err()
        {
            tracing::warn!("wasm epoch 心跳线程启动失败，wasm 调用将无法限时");
        }
        Some(engine)
    });
    slot.as_ref().ok_or_else(|| "wasm 引擎不可用".to_string())
}

thread_local! {
    /// 本条脚本线程持有的 wasm 实例。
    static HANDLES: RefCell<HashMap<u32, WasmInstance>> = RefCell::new(HashMap::new());
    static NEXT_HANDLE: Cell<u32> = const { Cell::new(1) };
}

/// 把会话日志当作 wasm 的标准输出/标准错误落盘。
struct LogStream {
    log: Arc<SessionLog>,
}

impl IsTerminal for LogStream {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdoutStream for LogStream {
    fn async_stream(&self) -> Box<dyn tokio::io::AsyncWrite + Send + Sync> {
        Box::new(LogAsyncWriter(self.log.clone()))
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(LogStream {
            log: self.log.clone(),
        })
    }
}

struct LogAsyncWriter(Arc<SessionLog>);

impl tokio::io::AsyncWrite for LogAsyncWriter {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        self.0.write_raw(buf);
        std::task::Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
}

#[async_trait]
impl Pollable for LogStream {
    async fn ready(&mut self) {}
}

#[async_trait]
impl OutputStream for LogStream {
    fn write(&mut self, bytes: Bytes) -> StreamResult<()> {
        self.log.write_raw(&bytes);
        Ok(())
    }

    fn flush(&mut self) -> StreamResult<()> {
        Ok(())
    }

    fn check_write(&mut self) -> StreamResult<usize> {
        Ok(MAX_CHUNK_LEN)
    }
}

/// 组件运行期的宿主状态。
struct WasmPluginState {
    table: ResourceTable,
    wasi: WasiCtx,
    http: WasiHttpCtx,
    /// manifest `[config]` 与 `[[env]]` 的快照，运行期不回查 manager。
    config: HashMap<String, String>,
    /// manifest `read` 声明，供 `assets.read-at` 校验。
    read_allow: Vec<String>,
    /// `assets.read-at` 的基准目录（即 data 目录）。
    data_root: PathBuf,
    limits: WasmLimits,
}

/// 按 Store 累计全部线性内存的占用：`StoreLimits::memory_size` 只限单条内存，
/// 而组件会拆成多个核心实例、各自拥有线性内存。
struct WasmLimits {
    memory_limit_bytes: usize,
    memory_used: usize,
    last_growth: usize,
}

impl WasmLimits {
    fn new(memory_limit_bytes: usize) -> Self {
        Self {
            memory_limit_bytes,
            memory_used: 0,
            last_growth: 0,
        }
    }
}

impl ResourceLimiter for WasmLimits {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let delta = desired.saturating_sub(current);
        let allow = self.memory_used.saturating_add(delta) <= self.memory_limit_bytes
            && maximum.is_none_or(|max| desired <= max);
        if allow {
            self.memory_used += delta;
            self.last_growth = delta;
        }
        Ok(allow)
    }

    fn memory_grow_failed(&mut self, _error: wasmtime::Error) -> wasmtime::Result<()> {
        self.memory_used = self.memory_used.saturating_sub(self.last_growth);
        self.last_growth = 0;
        Ok(())
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(maximum.is_none_or(|max| desired <= max))
    }

    fn instances(&self) -> usize {
        // 组件本身会拆成多个核心实例（主模块 + 适配/垫片），1 个连实例化都过不去。
        16
    }

    fn memories(&self) -> usize {
        16
    }
}

impl WasiView for WasmPluginState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl WasiHttpView for WasmPluginState {
    fn http(&mut self) -> WasiHttpCtxView<'_> {
        WasiHttpCtxView {
            ctx: &mut self.http,
            table: &mut self.table,
            hooks: wasmtime_wasi_http::default_hooks(),
        }
    }
}

impl lingchat::plugin_wasm::config::Host for WasmPluginState {
    fn get(&mut self, key: String) -> Option<String> {
        self.config.get(&key).cloned()
    }
}

impl lingchat::plugin_wasm::assets::Host for WasmPluginState {
    fn read_at(&mut self, path: String, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        assets::read_slice_in(&self.data_root, &self.read_allow, &path, offset, len as u64)
    }
}

/// 一个已实例化的组件。
struct WasmInstance {
    store: Store<WasmPluginState>,
    instance: Instance,
    /// 实例存活上限（从 `start` 起算），不是单次调用上限。
    deadline_at: Instant,
    timeout_ms: u64,
}

fn timeout_text(timeout_ms: u64) -> String {
    format!("wasm 实例已超时（{timeout_ms}ms），请重新 wasm_start")
}

fn ticks(timeout_ms: u64) -> u64 {
    timeout_ms.div_ceil(EPOCH_TICK_MS).max(1)
}

/// 错误摘要：只取首行，去掉 wasmtime 的多行 backtrace。
fn brief(error: &wasmtime::Error) -> String {
    error
        .to_string()
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

/// 把 wasmtime 的错误归一化成插件作者看得懂的文案。
fn normalize_error(error: wasmtime::Error, timeout_ms: u64) -> String {
    if let Some(trap) = error.downcast_ref::<Trap>() {
        if matches!(trap, Trap::Interrupt) {
            return timeout_text(timeout_ms);
        }
        return format!("wasm 调用失败：{}", brief(&error));
    }
    if let Some(exit) = error.downcast_ref::<I32Exit>() {
        return format!("wasm 组件调用 exit 结束（退出码 {}）", exit.0);
    }
    format!("wasm 调用失败：{}", brief(&error))
}

fn build_linker(engine: &Engine) -> Result<Linker<WasmPluginState>, String> {
    let mut linker: Linker<WasmPluginState> = Linker::new(engine);
    // 一次带入 wasi:io、clocks、random、cli 的 stdin/stdout/stderr 与 wasi:http。
    wasmtime_wasi_http::p2::add_to_linker_sync(&mut linker)
        .map_err(|e| format!("注册 WASI 能力失败：{}", brief(&e)))?;
    // proxy 子集不含这几项 cli 接口，单独补上。Rust 标准库（wasm32-wasip2）
    // 会 import terminal-* 做 isatty 判断，缺了会直接实例化失败。
    macro_rules! add_cli {
        ($($iface:ident),+ $(,)?) => {
            $(
                wasmtime_wasi::p2::bindings::sync::cli::$iface::add_to_linker::<_, WasiCli>(
                    &mut linker,
                    |t| t.cli(),
                )
                .map_err(|e| format!("注册 {} 失败：{}", stringify!($iface), brief(&e)))?;
            )+
        };
    }
    add_cli!(
        environment,
        exit,
        terminal_input,
        terminal_output,
        terminal_stdin,
        terminal_stdout,
        terminal_stderr,
    );
    lingchat::plugin_wasm::config::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s)
        .map_err(|e| format!("注册 config 能力失败：{}", brief(&e)))?;
    lingchat::plugin_wasm::assets::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s)
        .map_err(|e| format!("注册 assets 能力失败：{}", brief(&e)))?;
    Ok(linker)
}

/// 实例化组件所需的宿主输入（`start` 从运行中的插件收集，测试直接构造）。
pub(crate) struct HostInputs {
    pub(crate) file: PathBuf,
    pub(crate) config: HashMap<String, String>,
    pub(crate) read_allow: Vec<String>,
    pub(crate) data_root: PathBuf,
    pub(crate) log: Arc<SessionLog>,
    pub(crate) timeout_ms: u64,
    pub(crate) memory_limit_mb: Option<u64>,
}

/// 加载插件目录内的组件并实例化，返回本次脚本执行内的句柄。
pub(crate) fn start(
    path: &str,
    timeout_ms: u64,
    memory_limit_mb: Option<u64>,
) -> Result<u32, String> {
    let plugin_id = crate::host_api::current_plugin().ok_or("当前插件未知")?;
    let app = crate::app_handle().ok_or("宿主句柄未初始化")?;

    let root = script::plugin_root(&app, &plugin_id)?;
    let file = script::resolve_with_exts(&root, path, &["wasm"], "wasm 组件")?;

    let run_env = app
        .state::<Arc<crate::PluginManager>>()
        .plugin_run_env(&plugin_id);
    let config = run_env
        .config
        .iter()
        .map(|(k, v)| (k.clone(), config_value_to_text(v)))
        .chain(run_env.env.clone())
        .collect();

    let log = current_session_log().ok_or("会话日志不可用")?;
    let inputs = HostInputs {
        file,
        config,
        read_allow: run_env.read,
        data_root: ling_chat_main::api::data_dir(),
        log,
        timeout_ms,
        memory_limit_mb,
    };
    instantiate(inputs)
}

/// 按宿主输入编译并实例化组件，登记到本条线程的句柄表。
pub(crate) fn instantiate(inputs: HostInputs) -> Result<u32, String> {
    let timeout_ms = match inputs.timeout_ms {
        0 => DEFAULT_TIMEOUT_MS,
        n => n.min(MAX_TIMEOUT_MS),
    };
    let memory_limit_mb = inputs
        .memory_limit_mb
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MEMORY_LIMIT_MB)
        .min(MAX_MEMORY_LIMIT_MB);
    let deadline_at = Instant::now() + Duration::from_millis(timeout_ms);

    let engine = engine()?;
    let component = Component::from_file(engine, &inputs.file)
        .map_err(|e| format!("编译 wasm 组件失败：{}", brief(&e)))?;

    let remaining = deadline_at.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(timeout_text(timeout_ms));
    }

    let mut builder = WasiCtxBuilder::new();
    builder.stdout(LogStream {
        log: inputs.log.clone(),
    });
    builder.stderr(LogStream { log: inputs.log });

    let limits = WasmLimits::new((memory_limit_mb * 1024 * 1024) as usize);

    let mut store = Store::new(
        engine,
        WasmPluginState {
            table: ResourceTable::new(),
            wasi: builder.build(),
            http: WasiHttpCtx::new(),
            config: inputs.config,
            read_allow: inputs.read_allow,
            data_root: inputs.data_root,
            limits,
        },
    );
    store.limiter(|state| &mut state.limits);
    store.set_epoch_deadline(ticks(remaining.as_millis() as u64));

    let linker = build_linker(engine)?;
    let instance = match linker.instantiate(&mut store, &component) {
        Ok(instance) => instance,
        Err(e) => {
            if e.downcast_ref::<Trap>()
                .is_some_and(|t| matches!(t, Trap::Interrupt))
            {
                return Err(timeout_text(timeout_ms));
            }
            return Err(format!("实例化 wasm 组件失败：{}", brief(&e)));
        },
    };
    if deadline_at
        .saturating_duration_since(Instant::now())
        .is_zero()
    {
        return Err(timeout_text(timeout_ms));
    }

    let handle = NEXT_HANDLE.with(|cell| {
        let id = cell.get();
        cell.set(id.wrapping_add(1));
        id
    });
    HANDLES.with(|cell| {
        let Ok(mut handles) = cell.try_borrow_mut() else {
            return Err("wasm 句柄表不可用".to_string());
        };
        handles.insert(
            handle,
            WasmInstance {
                store,
                instance,
                deadline_at,
                timeout_ms,
            },
        );
        Ok(handle)
    })
}

fn config_value_to_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// 按名调用组件导出函数。入参序列化成 JSON 文本传入，返回值按 JSON 解析。
pub(crate) fn call(handle: u32, func: &str, args: &Value) -> Result<Value, String> {
    HANDLES.with(|cell| {
        let Ok(mut handles) = cell.try_borrow_mut() else {
            return Err("wasm 句柄表不可用".to_string());
        };
        let Some(instance) = handles.get_mut(&handle) else {
            return Err("wasm 句柄不存在或已随本次脚本执行结束释放".to_string());
        };
        let timeout_ms = instance.timeout_ms;
        let remaining = instance
            .deadline_at
            .saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(timeout_text(timeout_ms));
        }
        instance
            .store
            .set_epoch_deadline(ticks(remaining.as_millis() as u64));

        let text = serde_json::to_string(args).unwrap_or_else(|_| "null".to_string());
        let export = match instance
            .instance
            .get_typed_func::<(String,), (String,)>(&mut instance.store, func)
        {
            Ok(export) => export,
            Err(_) => return Err(signature_error(instance, func)),
        };
        let result = match export.call(&mut instance.store, (text,)) {
            Ok((result,)) => result,
            Err(e) => return Err(normalize_error(e, timeout_ms)),
        };
        Ok(serde_json::from_str::<Value>(&result).unwrap_or(Value::String(result)))
    })
}

/// 签名不符时把导出函数的实际签名写进错误文案。
fn signature_error(instance: &mut WasmInstance, func: &str) -> String {
    let Some(func_ref) = instance.instance.get_func(&mut instance.store, func) else {
        return format!("wasm 组件没有导出 {func}");
    };
    let component_func = func_ref.ty(&instance.store);
    let params = component_func
        .params()
        .map(|(_, ty)| describe_type(&ty))
        .collect::<Vec<_>>()
        .join(", ");
    let results = component_func
        .results()
        .map(|ty| describe_type(&ty))
        .collect::<Vec<_>>()
        .join(", ");
    format!("导出函数 {func} 的签名是 ({params}) -> ({results})，本宿主只接受 (string) -> string")
}

fn describe_type(ty: &wasmtime::component::Type) -> String {
    match ty {
        wasmtime::component::Type::String => "string".to_string(),
        other => format!("{other:?}").to_lowercase(),
    }
}

pub(crate) fn close(handle: u32) -> Result<(), String> {
    HANDLES.with(|cell| {
        let Ok(mut handles) = cell.try_borrow_mut() else {
            return Err("wasm 句柄表不可用".to_string());
        };
        match handles.remove(&handle) {
            Some(_) => Ok(()),
            None => Err("wasm 句柄不存在".to_string()),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/echo.wasm");

    struct Sandbox {
        dir: tempfile::TempDir,
        data_root: PathBuf,
        log_dir: PathBuf,
    }

    fn sandbox() -> Sandbox {
        let dir = tempfile::tempdir().expect("建临时目录");
        let data_root = dir.path().join("data");
        std::fs::create_dir_all(data_root.join("test")).expect("建数据目录");
        std::fs::write(data_root.join("test/asset.txt"), "hello-fixture-asset").expect("写素材");
        let log_dir = dir.path().join("log");
        Sandbox {
            dir,
            data_root,
            log_dir,
        }
    }

    fn inputs(sb: &Sandbox, timeout_ms: u64, memory_limit_mb: Option<u64>) -> HostInputs {
        HostInputs {
            file: PathBuf::from(FIXTURE),
            config: HashMap::from([("greeting".to_string(), "你好".to_string())]),
            read_allow: vec!["test".to_string()],
            data_root: sb.data_root.clone(),
            log: SessionLog::open_in(&sb.log_dir, "fixture"),
            timeout_ms,
            memory_limit_mb,
        }
    }

    fn read_log(dir: &std::path::Path) -> String {
        let entry = std::fs::read_dir(dir)
            .expect("读日志目录")
            .next()
            .expect("应有一个日志文件")
            .expect("日志目录项");
        std::fs::read_to_string(entry.path()).expect("读日志")
    }

    #[test]
    #[ignore = "需要 wasm fixture，见 tests/fixtures/README.md"]
    fn run_roundtrip_writes_log() {
        let sb = sandbox();
        let handle = instantiate(inputs(&sb, 0, None)).expect("实例化");
        let result = call(handle, "run", &json!("hi")).expect("调用");
        let text = result.as_str().expect("返回文本");
        assert!(text.contains(r#"input="hi""#), "{text}");
        assert!(text.contains("greeting=你好"), "{text}");
        assert!(text.contains("asset=16:"), "{text}");
        assert!(text.contains("tick="), "{text}");

        let log = read_log(&sb.log_dir);
        assert!(log.contains(r#"echo fixture stdout: "hi""#), "{log}");

        close(handle).expect("关闭");
        let err = call(handle, "run", &json!("hi")).unwrap_err();
        assert!(err.contains("句柄不存在"), "{err}");
        drop(sb.dir);
    }

    #[test]
    #[ignore = "需要 wasm fixture，见 tests/fixtures/README.md"]
    fn unknown_export_and_signature_mismatch() {
        let sb = sandbox();
        let handle = instantiate(inputs(&sb, 0, None)).expect("实例化");
        let err = call(handle, "nope", &json!("x")).unwrap_err();
        assert!(err.contains("没有导出"), "{err}");
        let err = call(handle, "no-args", &json!("x")).unwrap_err();
        assert!(err.contains("签名是 () -> (string)"), "{err}");
        let _ = close(handle);
        drop(sb.dir);
    }

    fn set_deadline(handle: u32, deadline_at: Instant) {
        HANDLES.with(|cell| {
            let mut handles = cell.try_borrow_mut().expect("句柄表");
            handles.get_mut(&handle).expect("句柄").deadline_at = deadline_at;
        });
    }

    #[test]
    #[ignore = "需要 wasm fixture，见 tests/fixtures/README.md"]
    fn epoch_timeout_and_expired_instance() {
        let sb = sandbox();
        let handle = instantiate(inputs(&sb, 0, None)).expect("实例化");
        set_deadline(handle, Instant::now() + Duration::from_millis(200));
        let err = call(handle, "spin", &json!("")).unwrap_err();
        assert!(err.contains("超时"), "{err}");
        let _ = close(handle);

        let handle = instantiate(inputs(&sb, 0, None)).expect("实例化");
        set_deadline(handle, Instant::now() - Duration::from_millis(1));
        let err = call(handle, "run", &json!("x")).unwrap_err();
        assert!(err.contains("超时"), "{err}");
        let _ = close(handle);
        drop(sb.dir);
    }

    #[test]
    #[ignore = "需要 wasm fixture，见 tests/fixtures/README.md"]
    fn memory_limit_rejects_growth() {
        let sb = sandbox();
        let handle = instantiate(inputs(&sb, 0, Some(2))).expect("实例化");
        let err = call(handle, "grow", &json!("")).unwrap_err();
        assert!(!err.is_empty());
        let _ = close(handle);
        drop(sb.dir);
    }
}
