# wasm 集成测试 fixture

`tests/fixtures/echo.wasm` 是 `crates/ling-chat-plugins/tests` 里 `#[ignore]` 测试用的最小
组件，源码在同目录 `echo/`。它导出 `run` / `spin` / `grow` / `no-args` 四个函数，用来
覆盖宿主的加载、调用、签名校验、超时与内存限额。

## 重新构建

需要 `cargo-component` 和 `wasm32-wasip2` target（构建用仓库当前 toolchain）：

```bash
cargo install cargo-component --locked
rustup target add wasm32-wasip2

cd crates/ling-chat-plugins/tests/fixtures/echo
cargo component build --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/echo_fixture.wasm ../echo.wasm
```

## 关于 wit/deps

`echo/wit/deps/` 是从 `crates/ling-chat-plugins/wit/deps/` 拷贝的 WASI 0.2.12 标准 WIT
（外加宿主的 `plugin-host.wit`），供 cargo-component 解析依赖。拷贝时删掉了所有
`@unstable(...)` 行：cargo-component 0.21 没有开启 WIT unstable feature 的入口，
留着会让 `wasi:cli` 引用不到 `wasi:clocks/timezone`。若以后重新拷贝，照做即可；
`plugin-host.wit` 有改动时也要同步一份到这里。

## 运行测试

```bash
cargo test -p ling-chat-plugins -- --ignored
```
