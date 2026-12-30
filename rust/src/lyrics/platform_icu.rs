//! Intl.Segmenter uses ICU's weighted CJK dictionary. ICU4X's greedy word
//! iterator can choose an earlier, longer prefix and move a shot boundary.
//! Prefer public native ICU, then Android's managed ICU. ICU4X remains
//! available when neither supplies a complete grapheme-aligned partition.

use folia_lyrics::WordSpan;
use std::ffi::{c_char, c_void};
use std::sync::LazyLock;

type Handle = *mut c_void;
type Open = unsafe extern "C" fn(i32, *const c_char, *const u16, i32, *mut i32) -> Handle;
type Next = unsafe extern "C" fn(Handle) -> i32;
type Close = unsafe extern "C" fn(Handle);

struct Api {
    open: Open,
    next: Next,
    status: Next,
    close: Close,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExA(name: *const c_char, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> Handle;
    fn FreeLibrary(module: Handle) -> i32;
}

#[cfg(target_os = "android")]
#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> Handle;
    fn dlsym(module: Handle, name: *const c_char) -> Handle;
    fn dlclose(module: Handle) -> i32;
}

static ICU: LazyLock<Option<Api>> = LazyLock::new(|| {
    // SAFETY: use system libraries only, and keep the module loaded for the
    // lifetime of its cached function pointers. No hard dependency on API 31.
    unsafe {
        #[cfg(windows)]
        let (module, symbol, release) = (
            LoadLibraryExA(c"icu.dll".as_ptr(), std::ptr::null_mut(), 0x800), // SYSTEM32
            GetProcAddress,
            FreeLibrary,
        );
        #[cfg(target_os = "android")]
        let (module, symbol, release) = (
            dlopen(c"libicu.so".as_ptr(), 2), // RTLD_NOW
            dlsym,
            dlclose,
        );
        if module.is_null() {
            return None;
        }
        let open = symbol(module, c"ubrk_open".as_ptr());
        let next = symbol(module, c"ubrk_next".as_ptr());
        let status = symbol(module, c"ubrk_getRuleStatus".as_ptr());
        let close = symbol(module, c"ubrk_close".as_ptr());
        if [open, next, status, close].iter().any(|p| p.is_null()) {
            release(module);
            return None;
        }
        // The public ICU C ABI uses a 32-bit enum for UErrorCode and
        // UBreakIteratorType. On both platforms UChar is a UTF-16 code unit.
        Some(Api {
            open: std::mem::transmute::<Handle, Open>(open),
            next: std::mem::transmute::<Handle, Next>(next),
            status: std::mem::transmute::<Handle, Next>(status),
            close: std::mem::transmute::<Handle, Close>(close),
        })
    }
});

struct BreakIterator(Handle, Close);

impl Drop for BreakIterator {
    fn drop(&mut self) {
        // SAFETY: this iterator owns one successful ubrk_open result.
        unsafe { (self.1)(self.0) }
    }
}

/// Return only complete partitions aligned to the lyric's grapheme timeline.
pub(super) fn han_word_spans(text: &str, offsets: &[usize]) -> Option<Vec<WordSpan>> {
    if !text.chars().any(super::is_han) {
        return None;
    }
    #[cfg(target_os = "android")]
    if ICU.is_none() {
        return managed::word_spans(text, offsets);
    }
    let api = ICU.as_ref()?;
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let len = i32::try_from(utf16.len()).ok()?;
    let mut error = 0;
    // SAFETY: UBRK_WORD = 1. ICU borrows the buffer until the iterator is
    // closed. The iterator drops before utf16, including on any early return.
    let raw = unsafe { (api.open)(1, c"und".as_ptr(), utf16.as_ptr(), len, &mut error) };
    if raw.is_null() {
        return None;
    }
    let iter = BreakIterator(raw, api.close);
    if error > 0 {
        return None;
    }
    collect_spans(offsets, || {
        // SAFETY: this thread has exclusive use of the open iterator.
        let boundary = unsafe { (api.next)(iter.0) };
        // UBRK_WORD_NONE statuses are in [0, 100).
        let blank = boundary != -1 && unsafe { (api.status)(iter.0) } < 100;
        Some((boundary, blank))
    })
}

fn collect_spans(
    offsets: &[usize],
    mut next: impl FnMut() -> Option<(i32, bool)>,
) -> Option<Vec<WordSpan>> {
    let mut spans = Vec::new();
    let mut start = 0;
    loop {
        let (boundary, blank) = next()?;
        if boundary == -1 {
            return (start + 1 == offsets.len()).then_some(spans);
        }
        let end = start + 1 + offsets.get(start + 1..)?.binary_search(&(boundary as usize)).ok()?;
        spans.push(WordSpan { start, end, blank });
        start = end;
    }
}

#[cfg(target_os = "android")]
pub(crate) use managed::remember_vm;

// API 26–30 ships android.icu.text.BreakIterator but no public libicu.so.
// The renderer is a native thread. Retain only the VM, never the calling
// thread's JNIEnv or a local Java reference. This runs during song compilation.
#[cfg(target_os = "android")]
mod managed {
    use super::{WordSpan, collect_spans};
    use jni::{JNIEnv, JavaVM};
    use std::sync::OnceLock;

    static VM: OnceLock<JavaVM> = OnceLock::new();

    pub(crate) fn remember_vm(env: &JNIEnv<'_>) {
        if VM.get().is_none() && let Ok(vm) = env.get_java_vm() {
            let _ = VM.set(vm);
        }
    }

    pub(super) fn word_spans(text: &str, offsets: &[usize]) -> Option<Vec<WordSpan>> {
        let mut env = VM.get()?.attach_current_thread_as_daemon().ok()?;
        if env.exception_check().ok()? {
            return None;
        }
        let result = env.with_local_frame(16, |env| -> jni::errors::Result<_> {
            let root = env.get_static_field("java/util/Locale", "ROOT", "Ljava/util/Locale;")?.l()?;
            let iter = env.call_static_method(
                "android/icu/text/BreakIterator",
                "getWordInstance",
                "(Ljava/util/Locale;)Landroid/icu/text/BreakIterator;",
                &[(&root).into()],
            )?.l()?;
            let line = env.new_string(text)?;
            env.call_method(&iter, "setText", "(Ljava/lang/String;)V", &[(&line).into()])?;
            Ok(collect_spans(offsets, || {
                let end = env.call_method(&iter, "next", "()I", &[]).ok()?.i().ok()?;
                let blank = end != -1
                    && env.call_method(&iter, "getRuleStatus", "()I", &[]).ok()?.i().ok()? < 100;
                Some((end, blank))
            }))
        });
        // A failed optional call must not leave an exception on the render thread.
        if env.exception_check().ok()? {
            let _ = env.exception_clear();
            return None;
        }
        result.ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn han_breaks_cover_whole_graphemes_and_keep_utf16_offsets() {
        if ICU.is_none() {
            return; // the portable path remains available without system ICU
        }
        for (text, expected) in [
            ("街灯亮起来", &["街灯", "亮", "起来"][..]),
            ("停一停再出发", &["停", "一停", "再", "出发"][..]),
        ] {
            let line = folia_core::Line { text: text.into(), end: 2.0, ..Default::default() };
            use super::super::{Punctuation, semantic_segments};
            for policy in [Punctuation::Separate, Punctuation::Append, Punctuation::Pin] {
                let segments = semantic_segments(&line, None, policy);
                assert_eq!(segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), expected);
                assert!(segments.iter().all(|s| s.is_word_like));
            }
        }
        // A supplementary scalar and a combining mark each occupy two code units.
        let spans = han_word_spans("𠮷 e\u{301} 月", &[0, 2, 3, 5, 6, 7]).unwrap();
        assert_eq!(spans.last().unwrap().end, 5);
        assert!(spans[1].blank);
        assert!(!spans[2].blank);
        assert!(han_word_spans("月 光", &[0, 2, 3]).is_none());
    }
}
