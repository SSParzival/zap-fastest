//! ZapFastest internals exposed for diagnostics and tests.

pub mod a11y;
pub mod account;
pub mod animation;
pub mod app;
pub mod app_lock;
pub mod archive;
pub mod audio;
pub mod automation;
pub mod autostart;
pub mod backdrop;
pub mod backend;
pub mod bidi;
pub mod blocking;
pub mod bounded_image;
pub mod call_audio;
mod call_codec;
mod call_processing;
mod call_transport;
pub mod calls;
pub mod camera;
pub mod chat_link;
#[cfg(target_os = "linux")]
pub mod clipboard;
pub mod config;
pub mod custom_emoji;
pub mod custom_font;
#[cfg(any(test, feature = "demo"))]
pub mod demo;
pub mod diagnostics;
pub mod emoji;
pub mod emoticons;
pub mod file_drag;
pub mod geo;
pub mod i18n;
pub mod image_cache;
pub mod image_preview;
pub mod ime;
pub mod local_avatars;
pub mod lottie;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod markup;
pub mod media_pause;
pub mod model;
pub mod motion;
pub mod mp4_guard;
pub mod nav;
pub mod new_group;
pub mod notify;
pub mod opener;
pub mod paths;
#[cfg(target_os = "linux")]
mod primary_selection;
pub mod privacy;
pub mod proxy;
pub mod qr;
pub mod safety;
pub mod settings;
pub mod single_instance;
pub mod sticker_meta;
pub mod sticker_search;
pub mod theme;
pub mod timestretch;
pub mod transcribe;
pub mod transcript;
pub mod transport;
pub mod tray_indicator;
pub mod ui;
pub mod undo;
pub mod updates;
pub mod util;
pub mod video;
pub mod voice;
pub mod wallpaper;
pub mod window;

/// Returns freed pages in the current thread's mimalloc heap to the OS.
/// Long-lived background threads (image decoding, archive worker) otherwise
/// retain peak allocations until that same thread allocates again.
pub fn purge_thread_heap() {
    // SAFETY: `mi_collect` only walks and purges the calling thread's heap.
    unsafe { libmimalloc_sys::mi_collect(true) };
}
