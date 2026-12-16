//! 把插件自带的 wasm 组件暴露给 Python 脚本：`wasm_start` / `wasm_call` / `wasm_close`。
//!
//! 这一层不门控平台：iOS 上 `crate::wasm` 走桩实现，返回错误信封，签名只有一份。

use rustpython_vm::{PyObjectRef, PyResult, VirtualMachine, function::KwArgs};
use serde_json::json;

use super::{kwargs_map, py_to_value, value_to_pyobject};

pub(super) fn wasm_start(
    path: String,
    kwargs: KwArgs<PyObjectRef>,
    vm: &VirtualMachine,
) -> PyResult<PyObjectRef> {
    let kwargs = kwargs_map(kwargs);
    let num = |key: &str| py_to_value(vm, kwargs.get(key)?).as_u64();
    let timeout_ms = num("timeout_ms").unwrap_or(0);
    let memory_limit_mb = num("memory_limit_mb");
    match crate::wasm::start(&path, timeout_ms, memory_limit_mb) {
        Ok(handle) => Ok(value_to_pyobject(
            vm,
            &json!({ "ok": true, "handle": handle }),
        )),
        Err(error) => Ok(value_to_pyobject(
            vm,
            &json!({ "ok": false, "error": error }),
        )),
    }
}

pub(super) fn wasm_call(
    handle: u32,
    func: String,
    args: PyObjectRef,
    vm: &VirtualMachine,
) -> PyResult<PyObjectRef> {
    let args = py_to_value(vm, &args);
    match crate::wasm::call(handle, &func, &args) {
        Ok(result) => Ok(value_to_pyobject(
            vm,
            &json!({ "ok": true, "result": result }),
        )),
        Err(error) => Ok(value_to_pyobject(
            vm,
            &json!({ "ok": false, "error": error }),
        )),
    }
}

pub(super) fn wasm_close(handle: u32, vm: &VirtualMachine) -> PyResult<PyObjectRef> {
    match crate::wasm::close(handle) {
        Ok(()) => Ok(value_to_pyobject(vm, &json!({ "ok": true }))),
        Err(error) => Ok(value_to_pyobject(
            vm,
            &json!({ "ok": false, "error": error }),
        )),
    }
}
