//! Byte-level decoders that several formats share: character sets, transfer encodings
//! (Base64, quoted-printable) and picture header sizes. Nothing here knows about a format.

pub mod charset;
pub mod heif;
pub mod picture;
pub mod transfer;
pub mod yuv;
