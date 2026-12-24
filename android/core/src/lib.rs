//! What Blinkr for Android shares with Blinkr for Windows. `Core.kt` calls these functions.
mod ads;
mod scene;
mod store;

use ads::Verdict;
use base64::prelude::{Engine as _, BASE64_STANDARD};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jintArray, jstring};
use jni::JNIEnv;
use std::path::Path;

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

fn give(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Use the rules prepared last time.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_open(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    ads::open(Path::new(&text(&mut env, &dir))) as jboolean
}

/// Prepare the lists in this folder and use them. Takes seconds.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_build(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    ads::build(Path::new(&text(&mut env, &dir))) as jboolean
}

#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_looksRight(mut env: JNIEnv, _: JClass, list: JString) -> jboolean {
    ads::looks_right(text(&mut env, &list).as_bytes()) as jboolean
}

/// Null lets the request pass, "" blocks it, and "type;base64 content" is an answer to give instead.
/// Android does not say what a request is for, so `kinds` can name more than one possibility, with commas.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_judge(mut env: JNIEnv, _: JClass, url: JString, page: JString, kinds: JString, method: JString) -> jstring {
    let (url, page) = (text(&mut env, &url), text(&mut env, &page));
    let (kinds, method) = (text(&mut env, &kinds), text(&mut env, &method));
    for kind in kinds.split(',') {
        match ads::judge(&url, &page, kind, &method) {
            Verdict::Pass => {}
            Verdict::Block => return give(&mut env, ""),
            Verdict::Instead(mime, body) => return give(&mut env, &format!("{mime};{}", BASE64_STANDARD.encode(body))),
        }
    }
    std::ptr::null_mut()
}

/// What to run in the pages of one host before their own scripts. "" when there is nothing to do.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_siteScript(mut env: JNIEnv, _: JClass, host: JString) -> jstring {
    let s = ads::site_script(&text(&mut env, &host));
    give(&mut env, &s)
}

#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_youtubeScript(mut env: JNIEnv, _: JClass) -> jstring {
    let s = ads::youtube_script();
    give(&mut env, &s)
}

/// Selectors to hide, one per line, for the classes and ids a page uses.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_hideMore(mut env: JNIEnv, _: JClass, page: JString, names: JString) -> jstring {
    let s = ads::hide_more(&text(&mut env, &page), &text(&mut env, &names)).join("\n");
    give(&mut env, &s)
}

/// An address, or a search for what was typed.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_resolve(mut env: JNIEnv, _: JClass, typed: JString, engine: jint) -> jstring {
    let s = store::resolve(&text(&mut env, &typed), engine.max(0) as usize);
    give(&mut env, &s)
}

/// A complete DNS-over-HTTPS address, or "" when it cannot be one.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_dohAddress(mut env: JNIEnv, _: JClass, typed: JString) -> jstring {
    let s = store::doh_address(&text(&mut env, &typed)).unwrap_or_default();
    give(&mut env, &s)
}

/// A wallpaper as ARGB colours, row by row.
#[no_mangle]
pub extern "system" fn Java_io_github_yovaraj_1collab_blinkr_Core_paint(env: JNIEnv, _: JClass, n: jint, w: jint, h: jint, accent: jint) -> jintArray {
    let px: Vec<jint> = scene::render(n.max(0) as usize, w, h, accent as u32 & 0xff_ffff).into_iter().map(|c| c as jint).collect();
    let Ok(out) = env.new_int_array(px.len() as i32) else { return std::ptr::null_mut() };
    let _ = env.set_int_array_region(&out, 0, &px);
    out.into_raw()
}
