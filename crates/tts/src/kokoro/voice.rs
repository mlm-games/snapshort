//! KokoroVoice: the neural [`Voice`] implementation. Text goes through the
//! snapshort-tts-text phonemizer, tokens through the candle model, and the
//! per-chunk waveforms are concatenated with pause markers honoured.

use std::collections::HashMap;
use std::path::Path;

use snapshort_tts_text::phonemize::{Chunk, Lexicon, Overrides, phonemize};
use snapshort_tts_text::Lang;

use super::model::KokoroModel;
use super::pth::{self, PthTensor};
use crate::catalog::NeuralVoice;
use crate::{Audio, Params, SAMPLE_RATE, TtsError, Voice, VoiceInfo};

pub struct KokoroVoice {
    info: VoiceInfo,
    model: KokoroModel,
    /// Voice style rows: 510 rows x 256 dims, row-major.
    style_rows: Vec<f32>,
    lexicon: Lexicon,
    vocab: HashMap<char, u16>,
}

impl KokoroVoice {
    /// Load from a downloaded package directory (catalogue layout).
    pub fn load(dir: &Path, voice: &NeuralVoice) -> Result<Self, TtsError> {
        let read = |name: &str| -> Result<Vec<u8>, TtsError> {
            std::fs::read(dir.join(name))
                .map_err(|e| TtsError::Model(format!("{name}: {e}")))
        };
        let pth_bytes = read("kokoro-v1_0.pth")?;
        let voice_bytes = read(voice.file)?;
        let dict_bytes = read("cmudict.dict")?;
        Self::from_bytes(voice.info, &pth_bytes, &voice_bytes, &dict_bytes)
    }

    /// Load from raw file bytes (the wasm OPFS path).
    pub fn from_bytes(
        info: VoiceInfo,
        pth_bytes: &[u8],
        voice_bytes: &[u8],
        dict_bytes: &[u8],
    ) -> Result<Self, TtsError> {
        let mut map = pth::load_pth(pth_bytes).map_err(|e| TtsError::Model(e.to_string()))?;
        pth::fold_weight_norm(&mut map);
        let model = KokoroModel::load(map).map_err(|e| TtsError::Model(e.to_string()))?;
        let voice_map =
            pth::load_pth(voice_bytes).map_err(|e| TtsError::Model(e.to_string()))?;
        let style_tensor: &PthTensor = voice_map
            .values()
            .next()
            .ok_or_else(|| TtsError::Model("empty voice pack".into()))?;
        let lexicon =
            Lexicon::parse_cmudict(dict_bytes).map_err(|e| TtsError::Model(e.to_string()))?;
        let mut vocab = HashMap::with_capacity(super::vocab::VOCAB.len());
        for (sym, id) in super::vocab::VOCAB {
            if let Some(ch) = sym.chars().next() {
                if sym.chars().count() == 1 {
                    vocab.insert(ch, *id);
                }
            }
        }
        Ok(Self {
            info,
            model,
            style_rows: style_tensor.data.clone(),
            lexicon,
            vocab,
        })
    }

    fn style_row(&self, phoneme_chars: usize) -> Result<Vec<f32>, TtsError> {
        let idx = phoneme_chars.saturating_sub(1).min(509);
        let start = idx * 256;
        let end = start + 256;
        if end > self.style_rows.len() {
            return Err(TtsError::Model("voice pack too small".into()));
        }
        Ok(self.style_rows[start..end].to_vec())
    }
}

impl Voice for KokoroVoice {
    fn info(&self) -> VoiceInfo {
        self.info
    }

    fn synthesize(&self, text: &str, params: &Params) -> Result<Audio, TtsError> {
        crate::check_text(text)?;
        params.check()?;
        let chunks = phonemize(text, Lang::EnUs, &self.lexicon, &Overrides::default())
            .map_err(|e| TtsError::Model(format!("phonemize: {e}")))?;
        let speed = params.pace.clamp(0.1, 4.0) as f32;
        let mut samples: Vec<f32> = Vec::new();
        for chunk in &chunks {
            match chunk {
                Chunk::Pause { millis } => {
                    let n = (SAMPLE_RATE as usize * (*millis as usize)) / 1000;
                    samples.resize(samples.len() + n, 0.0);
                }
                Chunk::Phonemes(ps) => {
                    let truncated: String = ps.chars().take(510).collect();
                    if truncated.trim().is_empty() {
                        continue;
                    }
                    let n_chars = truncated.chars().count();
                    let tokens: Vec<u16> = truncated
                        .chars()
                        .filter_map(|c| self.vocab.get(&c).copied())
                        .collect();
                    if tokens.is_empty() {
                        continue;
                    }
                    if !samples.is_empty() {
                        // Small breath between sentences.
                        samples.resize(samples.len() + SAMPLE_RATE as usize / 12, 0.0);
                    }
                    let style = self.style_row(n_chars)?;
                    let (audio, _dur) = self
                        .model
                        .forward(&tokens, &style, speed)
                        .map_err(|e| TtsError::Model(e.to_string()))?;
                    samples.extend_from_slice(&audio);
                }
            }
            if samples.len() as f64 / SAMPLE_RATE as f64 > crate::MAX_SECONDS {
                samples.truncate((crate::MAX_SECONDS * SAMPLE_RATE as f64) as usize);
                break;
            }
        }
        if samples.is_empty() {
            return Err(TtsError::Empty);
        }
        let samples = if params.semitones.abs() > 0.01 {
            pitch_shift(&samples, params.semitones as f32)
        } else {
            samples
        };
        Ok(Audio {
            samples,
            sample_rate: SAMPLE_RATE,
        })
    }
}

/// Crude pitch shift by linear resampling (changes tempo too, by design of
/// the semitone parameter at this slice's fidelity).
fn pitch_shift(samples: &[f32], semitones: f32) -> Vec<f32> {
    let factor = 2f32.powf(semitones / 12.0);
    if factor <= 0.01 {
        return samples.to_vec();
    }
    let out_len = (samples.len() as f64 / factor as f64) as usize;
    let mut out = vec![0f32; out_len];
    for i in 0..out_len {
        let pos = i as f64 * factor as f64;
        let lo = pos.floor() as usize;
        let frac = (pos - lo as f64) as f32;
        let a = samples.get(lo).copied().unwrap_or(0.0);
        let b = samples.get(lo + 1).copied().unwrap_or(a);
        out[i] = a * (1.0 - frac) + b * frac;
    }
    out
}
