//! The texts the build compressed into the exe (`build.rs`,
//! `write_compressed`): the page and the catalogs.

use av_utils::inflate;

// ----------------------------------------------------------------------------
/// The text `compressed`, one the build embedded, holds. It can't fail but
/// for a broken build, which then doesn't start.
pub fn text(compressed: &[u8]) -> String {
    let mut out = Vec::new();
    inflate::zlib(&mut out, compressed, usize::MAX).expect("an embedded text inflates");
    String::from_utf8(out).expect("an embedded text is UTF-8")
}
