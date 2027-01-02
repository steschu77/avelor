//! What the build compressed into the exe (`build.rs`, `write_compressed`):
//! the page, the catalogs and the sample vault.

use av_utils::inflate;

// ----------------------------------------------------------------------------
/// The text `compressed`, one the build embedded, holds. It can't fail but
/// for a broken build, which then doesn't start.
pub fn text(compressed: &[u8]) -> String {
    String::from_utf8(bytes(compressed)).expect("an embedded text is UTF-8")
}

// ----------------------------------------------------------------------------
/// `text` for what isn't one.
pub fn bytes(compressed: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    inflate::zlib(&mut out, compressed, usize::MAX).expect("what is embedded inflates");
    out
}
