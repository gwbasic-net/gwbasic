//! gwbasic in a browser. The interpreter waits for keys and for music, and a page must not wait,
//! so `web/build.mjs` runs Binaryen's Asyncify over the finished module: when `sleep` is called,
//! the whole stack is put aside and the page goes on, and later it is put back.

pub mod memfs;
pub mod text;

#[cfg(target_arch = "wasm32")]
mod host;
