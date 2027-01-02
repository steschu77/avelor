pub mod base64;
pub mod cancel;
pub mod charsets;
pub mod datetime;
pub mod error;
pub mod fnv;
pub mod fs;
pub mod glob;
pub mod id;
pub mod inflate;
pub mod logger;
pub mod mime;
pub mod patch;
pub mod random;
pub mod secret;
pub mod sha256;
pub mod text;
pub mod url;
pub mod zip;

// ----------------------------------------------------------------------------
/// The serde skip of a flag written only when it is set
/// (`skip_serializing_if = "is_false"`).
pub fn is_false(value: &bool) -> bool {
    !*value
}
