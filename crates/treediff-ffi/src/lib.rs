use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use treediff_lang::{LanguageId, ParseConfig, parse_source};
use treediff_match::{MatchConfig, diff_trees};

/// Computes a structural diff between `left_src` and `right_src` and returns
/// a newly allocated NUL-terminated JSON string (`schema_version: "1.0"`).
///
/// # Safety
/// - `left_src`, `right_src`, and optional `lang_hint` must be valid NUL-terminated UTF-8 C strings.
/// - Caller must free the returned pointer with `treediff_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn treediff_diff_json(
    left_src: *const c_char,
    right_src: *const c_char,
    lang_hint: *const c_char,
) -> *mut c_char {
    if left_src.is_null() || right_src.is_null() {
        return std::ptr::null_mut();
    }
    let left_str = unsafe { CStr::from_ptr(left_src) }
        .to_string_lossy()
        .into_owned();
    let right_str = unsafe { CStr::from_ptr(right_src) }
        .to_string_lossy()
        .into_owned();
    let lang = if lang_hint.is_null() {
        None
    } else {
        let hint = unsafe { CStr::from_ptr(lang_hint) }.to_string_lossy();
        LanguageId::from_name(&hint)
    };

    let dummy_path = lang.map(|l| format!("file.{}", l.as_str()));
    let p_ref = dummy_path.as_deref().map(Path::new);

    let lt = match parse_source(left_str, p_ref, lang, ParseConfig::default()) {
        Ok(t) => t,
        Err(e) => return to_c_error(&e.to_string()),
    };
    let rt = match parse_source(right_str, p_ref, lang, ParseConfig::default()) {
        Ok(t) => t,
        Err(e) => return to_c_error(&e.to_string()),
    };

    let res = diff_trees(&lt, &rt, "<left>", "<right>", MatchConfig::default());
    let json = serde_json::to_string(&res).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"));
    CString::new(json)
        .map(|c| c.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Frees a string returned by `treediff_diff_json`.
///
/// # Safety
/// `ptr` must have been returned by `treediff_diff_json` and not previously freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn treediff_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

fn to_c_error(msg: &str) -> *mut c_char {
    let json = serde_json::json!({ "error": msg }).to_string();
    CString::new(json)
        .map(|c| c.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
