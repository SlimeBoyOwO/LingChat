//! 集成测试 fixture：一个最小的插件自带 wasm 组件。
//!
//! 导出 `run(string) -> string`，内部依次用一次 `config.get`、`assets.read-at`、
//! 标准输出与 `wasi:clocks/monotonic-clock`，用来验证宿主的全链路；另有
//! `spin`（死循环，测超时）、`grow`（申请大块内存，测限额）、`no-args`（签名不符）。

#[allow(warnings)]
mod bindings;

use bindings::Guest;
use bindings::lingchat::plugin_wasm::{assets, config};
use bindings::wasi::clocks::monotonic_clock;

struct Component;

impl Guest for Component {
    fn run(input: String) -> String {
        let greeting = config::get("greeting").unwrap_or_else(|| "none".to_string());
        let bytes = match assets::read_at("test/asset.txt", 0, 16) {
            Ok(len) => format!("{}:{:?}", len.len(), len),
            Err(error) => format!("err:{error}"),
        };
        let tick = monotonic_clock::now();
        println!("echo fixture stdout: {input}");
        format!("input={input}|greeting={greeting}|asset={bytes}|tick={tick}")
    }

    fn spin(_input: String) -> String {
        let mut x = 0u64;
        loop {
            x = x.wrapping_add(1);
            std::hint::black_box(x);
        }
    }

    fn grow(_input: String) -> String {
        let mut buf = vec![0u8; 4 * 1024 * 1024];
        buf[0] = 1;
        std::hint::black_box(&buf);
        buf.len().to_string()
    }

    fn no_args() -> String {
        "no args".to_string()
    }
}

bindings::export!(Component with_types_in bindings);
