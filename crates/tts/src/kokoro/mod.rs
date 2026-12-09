//! Kokoro-82M neural voices (feature `kokoro`): a candle port of the
//! StyleTTS2-style generator, weights loaded from the pinned `.pth`
//! checkpoint via [`pth`].

pub mod pth;
pub mod vocab;

#[cfg(feature = "kokoro")]
pub mod model;
#[cfg(feature = "kokoro")]
pub mod voice;
