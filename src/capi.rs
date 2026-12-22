//! C ABI —— 给 **xpkg 的 core**（C）用。
//!
//! 为什么要它：xpkg 的 core 是 **C**（要小：2.5 KB(xz) 的地板），而能力本体是
//! Rust（zhhz）⇒ 两者之间要有��层 C ABI。
//!
//! **两段式**（先问长度、再拷）：内存只在 core 那侧分配 ⇒ 跨边界的分配/释放
//! 不会打架（Rust 的 allocator 与 C 的 malloc 不是一套）。
//!
//! **panic 绝不能穿过边界** —— 穿过去就是 abort 整个宿主进程（sqlite / python /
//! bash 一起死）⇒ 这里 `catch_unwind` + 负数返回码；**且 cdylib 必须用
//! `panic = "unwind"` 编**（见 Cargo.toml 的 `profile.release-capi`）。

use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::detect::detect_text;
use crate::engine::{Config, Converter};

/// 出错码（跨边界的错误一律用负数表示）
pub const ZHHZ_ERR_CONFIG: isize = -1; // 配置名不对
pub const ZHHZ_ERR_UTF8: isize = -2; // 文本不是合法 UTF-8
pub const ZHHZ_ERR_PANIC: isize = -3; // 内部 panic（被 catch 住了）

/// 转换：配置名 + UTF-8 文本 → UTF-8 文本。
///
/// * `out = NULL` ⇒ 只问长度（返回需要的字节数，不含结尾的 NUL）
/// * 否则把结果拷进 `out`（至多 `out_cap` 字节）
///
/// 返回：写出的字节数；出错返回负数（见上面的错误码）。
#[no_mangle]
pub extern "C" fn zhhz_convert(
    config: *const c_char,
    text: *const c_char,
    text_len: usize,
    out: *mut u8,
    out_cap: usize,
) -> isize {
    match catch_unwind(AssertUnwindSafe(|| {
        if config.is_null() || text.is_null() {
            return ZHHZ_ERR_CONFIG;
        }
        let name = match unsafe { CStr::from_ptr(config) }.to_str() {
            Ok(s) => s,
            Err(_) => return ZHHZ_ERR_CONFIG,
        };
        let cfg = match Config::parse(name) {
            Ok(c) => c,
            Err(_) => return ZHHZ_ERR_CONFIG,
        };
        let bytes = unsafe { std::slice::from_raw_parts(text as *const u8, text_len) };
        let s = match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return ZHHZ_ERR_UTF8,
        };
        let converted = Converter::new(cfg).convert(s);
        let ob = converted.as_bytes();
        if !out.is_null() && out_cap >= ob.len() {
            unsafe { std::ptr::copy_nonoverlapping(ob.as_ptr(), out, ob.len()) };
        }
        ob.len() as isize
    })) {
        Ok(v) => v,
        Err(_) => ZHHZ_ERR_PANIC,
    }
}

/// 判别字形：UTF-8 文本 → `"<区域>\t<置信度>"`（例如 `cn-s\t87`）。
///
/// 同样两段式；判不出来（没有汉字）返回 0 字节。
#[no_mangle]
pub extern "C" fn zhhz_detect(
    text: *const c_char,
    text_len: usize,
    out: *mut u8,
    out_cap: usize,
) -> isize {
    match catch_unwind(AssertUnwindSafe(|| {
        if text.is_null() {
            return ZHHZ_ERR_UTF8;
        }
        let bytes = unsafe { std::slice::from_raw_parts(text as *const u8, text_len) };
        let s = match std::str::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return ZHHZ_ERR_UTF8,
        };
        let result = match detect_text(s) {
            Some(d) => format!("{}\t{}", d.region.code(), d.confidence),
            None => String::new(),
        };
        let ob = result.as_bytes();
        if !out.is_null() && out_cap >= ob.len() {
            unsafe { std::ptr::copy_nonoverlapping(ob.as_ptr(), out, ob.len()) };
        }
        ob.len() as isize
    })) {
        Ok(v) => v,
        Err(_) => ZHHZ_ERR_PANIC,
    }
}

/// 合法的配置名（逗号分隔）—— 供调用方列出来。
#[no_mangle]
pub extern "C" fn zhhz_configs(out: *mut u8, out_cap: usize) -> isize {
    let names = Config::ALL
        .iter()
        .map(|c| c.name())
        .collect::<Vec<_>>()
        .join(",");
    let ob = names.as_bytes();
    if !out.is_null() && out_cap >= ob.len() {
        unsafe { std::ptr::copy_nonoverlapping(ob.as_ptr(), out, ob.len()) };
    }
    ob.len() as isize
}
