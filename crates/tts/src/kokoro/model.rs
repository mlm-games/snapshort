//! Candle port of Kokoro-82M inference (StyleTTS2-style generator):
//! ALBERT phoneme encoder -> duration/F0/energy prosody predictor ->
//! length regulation -> iSTFTNet decoder with hn-snf source excitation.
//! Weights come from the folded `.pth` map (see [`super::pth`]).

use candle_core::{DType, Device, Tensor};
use candle_nn::Module as _;
use std::collections::HashMap;

use super::pth::PthTensor;

const HIDDEN: usize = 512;
const STYLE: usize = 128;
const BERT_DIM: usize = 768;
const BERT_HEADS: usize = 12;
const BERT_FFN: usize = 2048;
const BERT_LAYERS: usize = 12;
const N_TOKEN: u16 = 178;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("kokoro weights: {0}")]
    Weights(String),
    #[error("kokoro forward: {0}")]
    Forward(String),
}

fn cerr<E: std::fmt::Display>(e: E) -> ModelError {
    ModelError::Forward(e.to_string())
}

pub struct Weights {
    map: HashMap<String, Tensor>,
}

impl Weights {
    pub fn from_pth_tensors(
        map: HashMap<String, PthTensor>,
        device: &Device,
    ) -> std::result::Result<Self, ModelError> {
        let mut tensors = HashMap::with_capacity(map.len());
        for (name, t) in map {
            let tensor = Tensor::from_vec(t.data, t.shape.as_slice(), device)
                .map_err(|e| ModelError::Weights(format!("{name}: {e}")))?;
            tensors.insert(name, tensor);
        }
        Ok(Self { map: tensors })
    }
    pub fn get(&self, name: &str) -> std::result::Result<Tensor, ModelError> {
        self.map
            .get(name)
            .cloned()
            .ok_or_else(|| ModelError::Weights(format!("missing tensor {name}")))
    }
    pub fn linear(&self, x: &Tensor, prefix: &str) -> std::result::Result<Tensor, ModelError> {
        let w = self.get(&format!("{prefix}.weight"))?;
        let b = self.get(&format!("{prefix}.bias"))?;
        linear(x, &w, &b)
    }
}

fn linear(x: &Tensor, w: &Tensor, b: &Tensor) -> std::result::Result<Tensor, ModelError> {
    let out_dim = w.dims()[0];
    let dims = x.dims().to_vec();
    let rows: usize = dims[..dims.len() - 1].iter().product();
    let cols = *dims.last().unwrap_or(&0);
    let y = x
        .reshape((rows, cols))
        .map_err(cerr)?
        .matmul(&w.t().map_err(cerr)?)
        .map_err(cerr)?
        .broadcast_add(b)
        .map_err(cerr)?;
    let mut out_dims = dims.clone();
    *out_dims.last_mut().unwrap() = out_dim;
    y.reshape(out_dims.as_slice()).map_err(cerr)
}

fn conv1d(
    x: &Tensor,
    w: &Tensor,
    b: &Tensor,
    padding: usize,
    stride: usize,
    dilation: usize,
    groups: usize,
) -> std::result::Result<Tensor, ModelError> {
    let conv = candle_nn::Conv1d::new(
        w.clone(),
        Some(b.clone()),
        candle_nn::Conv1dConfig {
            padding,
            stride,
            dilation,
            groups,
            ..Default::default()
        },
    );
    conv.forward(x).map_err(cerr)
}

fn conv_transpose1d(
    x: &Tensor,
    w: &Tensor,
    b: &Tensor,
    stride: usize,
    padding: usize,
    output_padding: usize,
    groups: usize,
) -> std::result::Result<Tensor, ModelError> {
    let conv = candle_nn::ConvTranspose1d::new(
        w.clone(),
        Some(b.clone()),
        candle_nn::ConvTranspose1dConfig {
            padding,
            stride,
            output_padding,
            dilation: 1,
            groups,
            ..Default::default()
        },
    );
    conv.forward(x).map_err(cerr)
}

fn layer_norm_last(
    x: &Tensor,
    weight: Option<&Tensor>,
    bias: Option<&Tensor>,
    eps: f64,
) -> std::result::Result<Tensor, ModelError> {
    let dims = (x.dims().len() - 1,);
    let mean = x.mean_keepdim(dims).map_err(cerr)?;
    let centered = x.broadcast_sub(&mean).map_err(cerr)?;
    let var = centered
        .sqr()
        .map_err(cerr)?
        .mean_keepdim(dims)
        .map_err(cerr)?;
    let denom = (var + eps).map_err(cerr)?.sqrt().map_err(cerr)?;
    let normed = centered.broadcast_div(&denom).map_err(cerr)?;
    let mut out = normed;
    if let Some(w) = weight {
        out = out.broadcast_mul(w).map_err(cerr)?;
    }
    if let Some(b) = bias {
        out = out.broadcast_add(b).map_err(cerr)?;
    }
    Ok(out)
}

/// InstanceNorm1d without affine (the checkpoint carries no norm params),
/// then AdaIN scale/shift from the style vector.
fn adain1d(
    x: &Tensor,
    style: &Tensor,
    wts: &Weights,
    prefix: &str,
) -> std::result::Result<Tensor, ModelError> {
    // x: (B, C, T); normalize per (b, c) over T.
    let dims = (2usize,);
    let mean = x.mean_keepdim(dims).map_err(cerr)?;
    let centered = x.broadcast_sub(&mean).map_err(cerr)?;
    let var = centered
        .sqr()
        .map_err(cerr)?
        .mean_keepdim(dims)
        .map_err(cerr)?;
    let denom = (var + 1e-5).map_err(cerr)?.sqrt().map_err(cerr)?;
    let normed = centered.broadcast_div(&denom).map_err(cerr)?;
    let h = wts.linear(style, &format!("{prefix}.fc"))?; // (B, 2C)
    let c = normed.dims()[1];
    let gamma = h
        .narrow(1, 0, c)
        .map_err(cerr)?
        .reshape((1, c, 1))
        .map_err(cerr)?;
    let beta = h
        .narrow(1, c, c)
        .map_err(cerr)?
        .reshape((1, c, 1))
        .map_err(cerr)?;
    normed
        .broadcast_mul(&(&gamma + 1.0).map_err(cerr)?)
        .and_then(|y| y.broadcast_add(&beta))
        .map_err(cerr)
}

/// AdaLayerNorm over channels (no learned norm affine), conditioned on style.
/// x: (B, T, C), style: (B, S) -> fc: (B, 2C) gamma/beta per channel.
fn ada_layer_norm(
    x: &Tensor,
    style: &Tensor,
    wts: &Weights,
    prefix: &str,
) -> std::result::Result<Tensor, ModelError> {
    let normed = layer_norm_last(x, None, None, 1e-5)?;
    let h = wts.linear(style, &format!("{prefix}.fc"))?;
    let c = x.dims()[2];
    let gamma = h
        .narrow(1, 0, c)
        .map_err(cerr)?
        .reshape((1, 1, c))
        .map_err(cerr)?;
    let beta = h
        .narrow(1, c, c)
        .map_err(cerr)?
        .reshape((1, 1, c))
        .map_err(cerr)?;
    normed
        .broadcast_mul(&(&gamma + 1.0).map_err(cerr)?)
        .and_then(|y| y.broadcast_add(&beta))
        .map_err(cerr)
}

fn snake(x: &Tensor, alpha: &Tensor) -> std::result::Result<Tensor, ModelError> {
    let s = x.broadcast_mul(alpha).map_err(cerr)?.sin().map_err(cerr)?;
    let sq = s.sqr().map_err(cerr)?;
    let term = sq.broadcast_div(alpha).map_err(cerr)?;
    x.broadcast_add(&term).map_err(cerr)
}

struct LstmWeights {
    w_ih: Tensor,
    w_hh: Tensor,
    b_ih: Tensor,
    b_hh: Tensor,
    w_ih_r: Tensor,
    w_hh_r: Tensor,
    b_ih_r: Tensor,
    b_hh_r: Tensor,
    hidden: usize,
}

fn load_lstm(wts: &Weights, prefix: &str) -> std::result::Result<LstmWeights, ModelError> {
    let g = |suffix: &str| wts.get(&format!("{prefix}.{suffix}"));
    let w_ih = g("weight_ih_l0")?;
    let hidden = w_ih.dims()[0] / 4;
    Ok(LstmWeights {
        w_ih,
        w_hh: g("weight_hh_l0")?,
        b_ih: g("bias_ih_l0")?,
        b_hh: g("bias_hh_l0")?,
        w_ih_r: g("weight_ih_l0_reverse")?,
        w_hh_r: g("weight_hh_l0_reverse")?,
        b_ih_r: g("bias_ih_l0_reverse")?,
        b_hh_r: g("bias_hh_l0_reverse")?,
        hidden,
    })
}

fn lstm_dir(
    x: &Tensor,
    w_ih: &Tensor,
    w_hh: &Tensor,
    b_ih: &Tensor,
    b_hh: &Tensor,
    hidden: usize,
    reverse: bool,
) -> std::result::Result<Tensor, ModelError> {
    // x: (1, T, D) batch-1 only (our call sites are always batch 1).
    let d_in0 = x.dims()[2];
    let flat = x
        .reshape((x.dims()[1] * d_in0,))
        .map_err(cerr)?
        .to_vec1::<f32>()
        .map_err(cerr)?;
    let inp: Vec<&[f32]> = flat.chunks_exact(d_in0).collect();
    let t_len = inp.len();
    let ih = w_ih.to_vec2::<f32>().map_err(cerr)?;
    let hh = w_hh.to_vec2::<f32>().map_err(cerr)?;
    let bih = b_ih.to_vec1::<f32>().map_err(cerr)?;
    let bhh = b_hh.to_vec1::<f32>().map_err(cerr)?;
    let d_in = if t_len > 0 { inp[0].len() } else { 0 };
    let mut h = vec![0f32; hidden];
    let mut c = vec![0f32; hidden];
    let mut outs: Vec<Vec<f32>> = vec![Vec::new(); t_len];
    let order: Vec<usize> = if reverse {
        (0..t_len).rev().collect()
    } else {
        (0..t_len).collect()
    };
    let mut gates = vec![0f32; 4 * hidden];
    for t in order {
        for g in gates.iter_mut() {
            *g = 0.0;
        }
        for (row, grow) in gates.iter_mut().enumerate() {
            let mut acc = bih[row] + bhh[row];
            for (k, xv) in inp[t].iter().enumerate() {
                acc += xv * ih[row][k];
            }
            for (k, hv) in h.iter().enumerate() {
                acc += hv * hh[row][k];
            }
            *grow = acc;
        }
        let _ = d_in;
        for k in 0..hidden {
            let i_gate = 1.0 / (1.0 + (-gates[k]).exp());
            let f_gate = 1.0 / (1.0 + (-gates[hidden + k]).exp());
            let g_gate = gates[2 * hidden + k].tanh();
            let o_gate = 1.0 / (1.0 + (-gates[3 * hidden + k]).exp());
            c[k] = f_gate * c[k] + i_gate * g_gate;
            h[k] = o_gate * c[k].tanh();
        }
        outs[t] = h.clone();
    }
    let flat: Vec<f32> = outs.into_iter().flatten().collect();
    Tensor::from_vec(flat, (1, t_len, hidden), x.device()).map_err(cerr)
}

/// Bidirectional LSTM over a (1, T, D) tensor -> (1, T, 2H).
fn bilstm(x: &Tensor, w: &LstmWeights) -> std::result::Result<Tensor, ModelError> {
    let fwd = lstm_dir(x, &w.w_ih, &w.w_hh, &w.b_ih, &w.b_hh, w.hidden, false)?;
    let bwd = lstm_dir(
        x, &w.w_ih_r, &w.w_hh_r, &w.b_ih_r, &w.b_hh_r, w.hidden, true,
    )?;
    Tensor::cat(&[&fwd, &bwd], 2).map_err(cerr)
}

pub struct KokoroModel {
    wts: Weights,
    device: Device,
}

impl KokoroModel {
    pub fn load(
        map: HashMap<String, super::pth::PthTensor>,
    ) -> std::result::Result<Self, ModelError> {
        let device = Device::Cpu;
        let wts = Weights::from_pth_tensors(map, &device)?;
        Ok(Self { wts, device })
    }

    /// tokens: phoneme ids WITHOUT boundary zeros (added here at both ends).
    /// style: (256,) voice vector. Returns (waveform samples, pred_dur).
    pub fn forward(
        &self,
        tokens: &[u16],
        style: &[f32],
        speed: f32,
    ) -> std::result::Result<(Vec<f32>, Vec<i64>), ModelError> {
        let mut ids: Vec<u32> = Vec::with_capacity(tokens.len() + 2);
        ids.push(0);
        ids.extend(tokens.iter().map(|t| *t as u32));
        ids.push(0);
        let t_len = ids.len();
        let dev = &self.device;
        let input_ids = Tensor::new(ids.clone(), dev)
            .map_err(cerr)?
            .reshape((1, t_len))
            .map_err(cerr)?;
        let style_t = Tensor::from_vec(style.to_vec(), (1, 256), dev).map_err(cerr)?;
        let s_prosody = style_t.narrow(1, 128, 128).map_err(cerr)?; // ref_s[:, 128:]
        let s_dec = style_t.narrow(1, 0, 128).map_err(cerr)?; // ref_s[:, :128]

        // BERT (ALBERT, shared layer).
        let bert = self.bert(&input_ids)?;
        let d_en = self.wts.linear(&bert, "bert_encoder")?; // (1,T,512)
        let d_en_t = d_en.transpose(1, 2).map_err(cerr)?; // (1,512,T)

        // DurationEncoder (predictor.text_encoder) -> (1,T,640)
        let d = self.duration_encoder(&d_en_t, &s_prosody, t_len)?;
        let x = {
            let xl = bilstm(&d, &self.predictor_lstm()?)?;
            xl
        };
        let dur_logits = self
            .wts
            .linear(&x, "predictor.duration_proj.linear_layer")?;
        let dur_sig = candle_nn::ops::sigmoid(&dur_logits).map_err(cerr)?;
        let dur_sum = dur_sig.sum_keepdim(2).map_err(cerr)?;
        let dur_scaled = (dur_sum / speed as f64).map_err(cerr)?;
        let pred_dur_f = dur_scaled
            .round()
            .map_err(cerr)?
            .clamp(1f64, f64::INFINITY)
            .map_err(cerr)?
            .reshape((t_len,))
            .map_err(cerr)?
            .to_vec1::<f32>()
            .map_err(cerr)?;
        let pred_dur: Vec<i64> = pred_dur_f.iter().map(|v| *v as i64).collect();
        let total_frames: usize = pred_dur.iter().map(|d| *d as usize).sum();

        // Length regulation by gathering rows.
        let expand =
            |t: &Tensor| -> std::result::Result<Tensor, ModelError> { expand_time(t, &pred_dur) };
        let en = expand(&d)?; // (1,Tn,640)
        let (f0_curve, n_curve) = self.f0_n_train(&en, &s_prosody)?;
        let t_en = self.text_encoder(&input_ids, t_len)?; // (1,512,T)
        let asr = expand(&t_en.transpose(1, 2).map_err(cerr)?)?
            .transpose(1, 2)
            .map_err(cerr)?; // (1,512,Tn)
        let audio = self.decoder(&asr, &f0_curve, &n_curve, &s_dec, total_frames)?;
        Ok((audio, pred_dur))
    }

    fn predictor_lstm(&self) -> std::result::Result<LstmWeights, ModelError> {
        load_lstm(&self.wts, "predictor.lstm")
    }

    fn bert(&self, input_ids: &Tensor) -> std::result::Result<Tensor, ModelError> {
        let wts = &self.wts;
        let t_len = input_ids.dims()[1];
        let word_emb = wts.get("bert.embeddings.word_embeddings.weight")?;
        let pos_emb = wts.get("bert.embeddings.position_embeddings.weight")?;
        let type_emb = wts.get("bert.embeddings.token_type_embeddings.weight")?;
        let ln_w = wts.get("bert.embeddings.LayerNorm.weight")?;
        let ln_b = wts.get("bert.embeddings.LayerNorm.bias")?;
        let positions: Vec<u32> = (0..t_len as u32).collect();
        let pos_ids = Tensor::new(positions, &self.device)
            .map_err(cerr)?
            .reshape((1, t_len))
            .map_err(cerr)?;
        let zeros = Tensor::zeros((1, t_len), DType::U32, &self.device).map_err(cerr)?;
        let flat_ids = input_ids.reshape((t_len,)).map_err(cerr)?;
        let mut emb = word_emb
            .index_select(&flat_ids, 0)
            .map_err(cerr)?
            .reshape((1, t_len, 128))
            .map_err(cerr)?;
        let pos_flat = pos_ids.reshape((t_len,)).map_err(cerr)?;
        let zero_flat = zeros.reshape((t_len,)).map_err(cerr)?;
        emb = emb
            .broadcast_add(
                &pos_emb
                    .index_select(&pos_flat, 0)
                    .map_err(cerr)?
                    .reshape((1, t_len, 128))
                    .map_err(cerr)?,
            )
            .map_err(cerr)?;
        emb = emb
            .broadcast_add(
                &type_emb
                    .index_select(&zero_flat, 0)
                    .map_err(cerr)?
                    .reshape((1, t_len, 128))
                    .map_err(cerr)?,
            )
            .map_err(cerr)?;
        let emb = layer_norm_last(&emb, Some(&ln_w), Some(&ln_b), 1e-12)?;
        let mut hidden = wts.linear(&emb, "bert.encoder.embedding_hidden_mapping_in")?;

        let lp = "bert.encoder.albert_layer_groups.0.albert_layers.0";
        let q_w = wts.get(&format!("{lp}.attention.query.weight"))?;
        let q_b = wts.get(&format!("{lp}.attention.query.bias"))?;
        let k_w = wts.get(&format!("{lp}.attention.key.weight"))?;
        let k_b = wts.get(&format!("{lp}.attention.key.bias"))?;
        let v_w = wts.get(&format!("{lp}.attention.value.weight"))?;
        let v_b = wts.get(&format!("{lp}.attention.value.bias"))?;
        let att_dense_w = wts.get(&format!("{lp}.attention.dense.weight"))?;
        let att_dense_b = wts.get(&format!("{lp}.attention.dense.bias"))?;
        let att_ln_w = wts.get(&format!("{lp}.attention.LayerNorm.weight"))?;
        let att_ln_b = wts.get(&format!("{lp}.attention.LayerNorm.bias"))?;
        let ffn_w = wts.get(&format!("{lp}.ffn.weight"))?;
        let ffn_b = wts.get(&format!("{lp}.ffn.bias"))?;
        let ffn_out_w = wts.get(&format!("{lp}.ffn_output.weight"))?;
        let ffn_out_b = wts.get(&format!("{lp}.ffn_output.bias"))?;
        let full_ln_w = wts.get(&format!("{lp}.full_layer_layer_norm.weight"))?;
        let full_ln_b = wts.get(&format!("{lp}.full_layer_layer_norm.bias"))?;

        let head_dim = BERT_DIM / BERT_HEADS;
        for _ in 0..BERT_LAYERS {
            let q = linear(&hidden, &q_w, &q_b)?;
            let k = linear(&hidden, &k_w, &k_b)?;
            let v = linear(&hidden, &v_w, &v_b)?;
            let q = q
                .reshape((1, t_len, BERT_HEADS, head_dim))
                .map_err(cerr)?
                .transpose(1, 2)
                .map_err(cerr)?;
            let k = k
                .reshape((1, t_len, BERT_HEADS, head_dim))
                .map_err(cerr)?
                .transpose(1, 2)
                .map_err(cerr)?;
            let v = v
                .reshape((1, t_len, BERT_HEADS, head_dim))
                .map_err(cerr)?
                .transpose(1, 2)
                .map_err(cerr)?;
            let scores = q.matmul(&k.transpose(2, 3).map_err(cerr)?).map_err(cerr)?;
            let scores = (scores / (head_dim as f64).sqrt()).map_err(cerr)?;
            let attn = candle_nn::ops::softmax(&scores, 3).map_err(cerr)?;
            let ctx = attn.matmul(&v).map_err(cerr)?;
            let ctx = ctx
                .transpose(1, 2)
                .map_err(cerr)?
                .reshape((1, t_len, BERT_DIM))
                .map_err(cerr)?;
            let att_out = linear(&ctx, &att_dense_w, &att_dense_b)?;
            let hidden2 = layer_norm_last(
                &(att_out + &hidden).map_err(cerr)?,
                Some(&att_ln_w),
                Some(&att_ln_b),
                1e-12,
            )?;
            let inter = linear(&hidden2, &ffn_w, &ffn_b)?.gelu_erf().map_err(cerr)?;
            let ffn_out = linear(&inter, &ffn_out_w, &ffn_out_b)?;
            hidden = layer_norm_last(
                &(ffn_out + &hidden2).map_err(cerr)?,
                Some(&full_ln_w),
                Some(&full_ln_b),
                1e-12,
            )?;
        }
        Ok(hidden)
    }

    fn duration_encoder(
        &self,
        d_en: &Tensor,
        style: &Tensor,
        t_len: usize,
    ) -> std::result::Result<Tensor, ModelError> {
        // d_en: (1,512,T) -> (1,T,640) with style concat, then 3x (BiLSTM, AdaLN).
        let mut x = d_en.transpose(1, 2).map_err(cerr)?; // (1,T,512)
        let style_exp = style
            .reshape((1, 1, STYLE))
            .map_err(cerr)?
            .broadcast_as((1, t_len, STYLE))
            .map_err(cerr)?;
        x = Tensor::cat(&[&x, &style_exp], 2).map_err(cerr)?; // (1,T,640)
        for (li, ai) in [(0, 1), (2, 3), (4, 5)] {
            let lstm = load_lstm(&self.wts, &format!("predictor.text_encoder.lstms.{li}"))?;
            x = bilstm(&x, &lstm)?;
            x = ada_layer_norm(
                &x,
                style,
                &self.wts,
                &format!("predictor.text_encoder.lstms.{ai}"),
            )?;
            let style_exp = style
                .reshape((1, 1, STYLE))
                .map_err(cerr)?
                .broadcast_as((1, t_len, STYLE))
                .map_err(cerr)?;
            x = Tensor::cat(&[&x, &style_exp], 2).map_err(cerr)?;
        }
        Ok(x)
    }

    fn f0_n_train(
        &self,
        en: &Tensor,
        style: &Tensor,
    ) -> std::result::Result<(Tensor, Tensor), ModelError> {
        let shared = load_lstm(&self.wts, "predictor.shared")?;
        let x = bilstm(en, &shared)?; // (1,Tn,512)
        let mut f0 = x.transpose(1, 2).map_err(cerr)?;
        for blk in 0..3 {
            f0 = self.adain_res_blk(&f0, style, &format!("predictor.F0.{blk}"), blk == 1)?;
        }
        let f0 = conv1d(
            &f0,
            &self.wts.get("predictor.F0_proj.weight")?,
            &self.wts.get("predictor.F0_proj.bias")?,
            0,
            1,
            1,
            1,
        )?;
        let mut n = x.transpose(1, 2).map_err(cerr)?;
        for blk in 0..3 {
            n = self.adain_res_blk(&n, style, &format!("predictor.N.{blk}"), blk == 1)?;
        }
        let n = conv1d(
            &n,
            &self.wts.get("predictor.N_proj.weight")?,
            &self.wts.get("predictor.N_proj.bias")?,
            0,
            1,
            1,
            1,
        )?;
        Ok((
            f0.reshape((f0.dims()[2],)).map_err(cerr)?,
            n.reshape((n.dims()[2],)).map_err(cerr)?,
        ))
    }

    /// AdainResBlk1d (modules.py): norm->act->pool->conv1->norm->act->conv2,
    /// shortcut with optional x2 nearest upsample + 1x1 conv.
    /// x: (1,Cin,T), returns (1,Cout,T') where T' = 2T when upsampled.
    fn adain_res_blk(
        &self,
        x: &Tensor,
        style: &Tensor,
        prefix: &str,
        upsample: bool,
    ) -> std::result::Result<Tensor, ModelError> {
        let wts = &self.wts;
        let shortcut_in = if upsample {
            upsample_nearest2(x)?
        } else {
            x.clone()
        };
        let shortcut = if wts.map.contains_key(&format!("{prefix}.conv1x1.weight")) {
            let w = wts.get(&format!("{prefix}.conv1x1.weight"))?;
            let b = match wts.get(&format!("{prefix}.conv1x1.bias")) {
                Ok(b) => b,
                Err(_) => Tensor::zeros((w.dims()[0],), DType::F32, x.device()).map_err(cerr)?,
            };
            conv1d(&shortcut_in, &w, &b, 0, 1, 1, 1)?
        } else {
            shortcut_in
        };
        let mut h = adain1d(x, style, wts, &format!("{prefix}.norm1"))?;
        h = candle_nn::ops::leaky_relu(&h, 0.2).map_err(cerr)?;
        if upsample {
            // depthwise ConvTranspose1d k3 s2 g=Cin p1 out_pad1
            let c = x.dims()[1];
            let w = wts.get(&format!("{prefix}.pool.weight"))?;
            let b = wts.get(&format!("{prefix}.pool.bias"))?;
            h = conv_transpose1d(&h, &w, &b, 2, 1, 1, c)?;
        }
        h = conv1d(
            &h,
            &wts.get(&format!("{prefix}.conv1.weight"))?,
            &wts.get(&format!("{prefix}.conv1.bias"))?,
            1,
            1,
            1,
            1,
        )?;
        h = adain1d(&h, style, wts, &format!("{prefix}.norm2"))?;
        h = candle_nn::ops::leaky_relu(&h, 0.2).map_err(cerr)?;
        h = conv1d(
            &h,
            &wts.get(&format!("{prefix}.conv2.weight"))?,
            &wts.get(&format!("{prefix}.conv2.bias"))?,
            1,
            1,
            1,
            1,
        )?;
        let sum = (h + &shortcut).map_err(cerr)?;
        (sum / std::f64::consts::SQRT_2).map_err(cerr)
    }

    fn text_encoder(
        &self,
        input_ids: &Tensor,
        t_len: usize,
    ) -> std::result::Result<Tensor, ModelError> {
        let wts = &self.wts;
        let emb = wts.get("text_encoder.embedding.weight")?;
        let mut x = emb
            .index_select(&input_ids.reshape((t_len,)).map_err(cerr)?, 0)
            .map_err(cerr)?
            .reshape((1, t_len, HIDDEN))
            .map_err(cerr)?
            .transpose(1, 2)
            .map_err(cerr)?; // (1,512,T)
        for layer in 0..3 {
            let p = format!("text_encoder.cnn.{layer}");
            x = conv1d(
                &x,
                &wts.get(&format!("{p}.0.weight"))?,
                &wts.get(&format!("{p}.0.bias"))?,
                2,
                1,
                1,
                1,
            )?;
            // LayerNorm over channels: transpose -> LN(last) -> transpose
            let xt = x.transpose(1, 2).map_err(cerr)?;
            let xt = layer_norm_last(
                &xt,
                Some(&wts.get(&format!("{p}.1.gamma"))?),
                Some(&wts.get(&format!("{p}.1.beta"))?),
                1e-5,
            )?;
            x = xt.transpose(1, 2).map_err(cerr)?;
            x = candle_nn::ops::leaky_relu(&x, 0.2).map_err(cerr)?;
        }
        let x = x.transpose(1, 2).map_err(cerr)?; // (1,T,512)
        let lstm = load_lstm(wts, "text_encoder.lstm")?;
        let y = bilstm(&x, &lstm)?; // (1,T,512)
        y.transpose(1, 2).map_err(cerr)
    }

    fn decoder(
        &self,
        asr: &Tensor,
        f0_curve: &Tensor,
        n_curve: &Tensor,
        style: &Tensor,
        _total_frames: usize,
    ) -> std::result::Result<Vec<f32>, ModelError> {
        let wts = &self.wts;
        let down = |c: &Tensor, name: &str| -> std::result::Result<Tensor, ModelError> {
            let w = wts.get(&format!("decoder.{name}.weight"))?;
            let b = wts.get(&format!("decoder.{name}.bias"))?;
            let c3 = c.reshape((1, 1, c.dims()[0])).map_err(cerr)?;
            conv1d(&c3, &w, &b, 1, 2, 1, 1)
        };
        let f0d = down(f0_curve, "F0_conv")?; // (1,1,Tn/2)
        let nd = down(n_curve, "N_conv")?;
        let cat = |parts: &[&Tensor]| Tensor::cat(parts, 1).map_err(cerr);
        let x = cat(&[asr, &f0d, &nd])?;
        let mut x = self.adain_res_blk(&x, style, "decoder.encode", false)?;
        let asr_res = {
            let w = wts.get("decoder.asr_res.0.weight")?;
            let b = wts.get("decoder.asr_res.0.bias")?;
            conv1d(asr, &w, &b, 0, 1, 1, 1)?
        };
        for blk in 0..4 {
            x = cat(&[&x, &asr_res, &f0d, &nd])?;
            x = self.adain_res_blk(&x, style, &format!("decoder.decode.{blk}"), blk == 3)?;
        }
        self.generator(&x, style, f0_curve)
    }

    fn generator(
        &self,
        x: &Tensor,
        style: &Tensor,
        f0_curve: &Tensor,
    ) -> std::result::Result<Vec<f32>, ModelError> {
        let wts = &self.wts;
        let f0_frames = f0_curve.dims()[0];
        let f0_samples: Vec<f32> = f0_curve.to_vec1::<f32>().map_err(cerr)?;
        let lin_w = wts.get("decoder.generator.m_source.l_linear.weight")?;
        let lin_b = wts.get("decoder.generator.m_source.l_linear.bias")?;
        let lin_w: Vec<f32> = lin_w.to_vec2::<f32>().map_err(cerr)?[0].clone();
        let lin_b: f32 = lin_b.to_vec1::<f32>().map_err(cerr)?[0];
        let har = sine_source(&f0_samples, &lin_w, lin_b); // sample-rate sine merge
        let har_spec = stft(&har); // (22, Tspec) mag+phase
        let t_spec = har_spec[0].len();
        let har_t =
            Tensor::from_vec(har_spec.concat(), (1, 22, t_spec), &self.device).map_err(cerr)?;
        let mut x = x.clone();
        let ups_rates = [10usize, 6];
        let ups_kernels = [20usize, 12];
        for i in 0..2 {
            x = candle_nn::ops::leaky_relu(&x, 0.1).map_err(cerr)?;
            // noise branch: conv on harmonic spec, then AdaINResBlock1
            let xs = conv1d(
                &har_t,
                &wts.get(&format!("decoder.generator.noise_convs.{i}.weight"))?,
                &wts.get(&format!("decoder.generator.noise_convs.{i}.bias"))?,
                if i == 0 { 3 } else { 0 },
                if i == 0 { 6 } else { 1 },
                1,
                1,
            )?;
            let xs =
                self.adain_res_block1(&xs, style, &format!("decoder.generator.noise_res.{i}"))?;
            x = conv_transpose1d(
                &x,
                &wts.get(&format!("decoder.generator.ups.{i}.weight"))?,
                &wts.get(&format!("decoder.generator.ups.{i}.bias"))?,
                ups_rates[i],
                (ups_kernels[i] - ups_rates[i]) / 2,
                0,
                1,
            )?;
            if i == 1 {
                x = reflect_pad_left1(&x)?;
            }
            x = (x + &xs).map_err(cerr)?;
            let mut acc: Option<Tensor> = None;
            for j in 0..3 {
                let y = self.adain_res_block1(
                    &x,
                    style,
                    &format!("decoder.generator.resblocks.{}", i * 3 + j),
                )?;
                acc = Some(match acc {
                    None => y,
                    Some(a) => (a + &y).map_err(cerr)?,
                });
            }
            x = (acc.unwrap() / 3.0).map_err(cerr)?;
        }
        let x = candle_nn::ops::leaky_relu(&x, 0.01).map_err(cerr)?;
        let x = conv1d(
            &x,
            &wts.get("decoder.generator.conv_post.weight")?,
            &wts.get("decoder.generator.conv_post.bias")?,
            3,
            1,
            1,
            1,
        )?;
        let t_out = x.dims()[2];
        let spec = x.narrow(1, 0, 11).map_err(cerr)?.exp().map_err(cerr)?;
        let phase = x.narrow(1, 11, 11).map_err(cerr)?.sin().map_err(cerr)?;
        let spec_v: Vec<Vec<f32>> = spec
            .contiguous()
            .map_err(cerr)?
            .reshape((11, t_out))
            .map_err(cerr)?
            .to_vec2::<f32>()
            .map_err(cerr)?;
        let phase_v: Vec<Vec<f32>> = phase
            .contiguous()
            .map_err(cerr)?
            .reshape((11, t_out))
            .map_err(cerr)?
            .to_vec2::<f32>()
            .map_err(cerr)?;
        Ok(istft(&spec_v, &phase_v))
    }

    /// AdaINResBlock1 (istftnet.py): 3 dilated convs + Snake, residual.
    fn adain_res_block1(
        &self,
        x: &Tensor,
        style: &Tensor,
        prefix: &str,
    ) -> std::result::Result<Tensor, ModelError> {
        let wts = &self.wts;
        let mut out = x.clone();
        for i in 0..3 {
            let dilation = [1usize, 3, 5][i];
            let mut h = adain1d(&out, style, wts, &format!("{prefix}.adain1.{i}"))?;
            let a1 = wts.get(&format!("{prefix}.alpha1.{i}"))?;
            h = snake(&h, &a1)?;
            let w1 = wts.get(&format!("{prefix}.convs1.{i}.weight"))?;
            let pad1 = dilation * (w1.dims()[2] - 1) / 2;
            h = conv1d(
                &h,
                &w1,
                &wts.get(&format!("{prefix}.convs1.{i}.bias"))?,
                pad1,
                1,
                dilation,
                1,
            )?;
            h = adain1d(&h, style, wts, &format!("{prefix}.adain2.{i}"))?;
            let a2 = wts.get(&format!("{prefix}.alpha2.{i}"))?;
            h = snake(&h, &a2)?;
            let w2 = wts.get(&format!("{prefix}.convs2.{i}.weight"))?;
            let pad2 = (w2.dims()[2] - 1) / 2;
            h = conv1d(
                &h,
                &w2,
                &wts.get(&format!("{prefix}.convs2.{i}.bias"))?,
                pad2,
                1,
                1,
                1,
            )?;
            out = (h + &out).map_err(cerr)?;
        }
        Ok(out)
    }
}

fn expand_time(x: &Tensor, pred_dur: &[i64]) -> std::result::Result<Tensor, ModelError> {
    // x: (1, T, C) -> (1, sum(dur), C) via index_select on dim 1.
    let mut idx: Vec<u32> = Vec::new();
    for (t, d) in pred_dur.iter().enumerate() {
        for _ in 0..*d {
            idx.push(t as u32);
        }
    }
    let total = idx.len();
    let idx_t = Tensor::new(idx, x.device()).map_err(cerr)?;
    let c = x.dims()[2];
    x.reshape((x.dims()[1], c))
        .map_err(cerr)?
        .index_select(&idx_t, 0)
        .map_err(cerr)?
        .reshape((1, total, c))
        .map_err(cerr)
}

fn upsample_nearest2(x: &Tensor) -> std::result::Result<Tensor, ModelError> {
    let t = x.dims()[2];
    let mut idx: Vec<u32> = Vec::with_capacity(t * 2);
    for i in 0..t {
        idx.push(i as u32);
        idx.push(i as u32);
    }
    let idx_t = Tensor::new(idx, x.device()).map_err(cerr)?;
    x.index_select(&idx_t, 2).map_err(cerr)
}

fn reflect_pad_left1(x: &Tensor) -> std::result::Result<Tensor, ModelError> {
    // ReflectionPad1d((1, 0)): prepend x[..., 1].
    let one = x.narrow(2, 1, 1).map_err(cerr)?;
    Tensor::cat(&[&one, x], 2).map_err(cerr)
}

// ---- SineGen (hn-snf source) + STFT, in plain f32 ---------------------

struct Rng(u64);
impl Rng {
    fn next_f32(&mut self) -> f32 {
        // SplitMix64 -> [0,1)
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }
    fn next_gauss(&mut self) -> f32 {
        // Box-Muller (one spare discarded; simplicity over speed here).
        let u1 = self.next_f32().max(1e-9);
        let u2 = self.next_f32();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }
}

/// SineGen + source merge at sample rate from per-frame F0 (80 Hz frames,
/// upsampled nearest x300 to 24 kHz). Deterministic PRNG (seed 0x2545...):
/// the reference model draws these from torch RNG; ours is a fixed draw so
/// synthesis is reproducible.
fn sine_source(f0_frames: &[f32], lin_w: &[f32], lin_b: f32) -> Vec<f32> {
    const SR: f32 = 24_000.0;
    const UPS: usize = 300;
    const HAR_DIM: usize = 9;
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut rand_ini = [0f32; HAR_DIM];
    for slot in rand_ini.iter_mut().skip(1) {
        *slot = rng.next_f32();
    }
    let n_frames = f0_frames.len();
    let n_samples = n_frames * UPS;
    // rad per sample per harmonic.
    let mut rad_samples = vec![0f32; n_samples * HAR_DIM];
    for f in 0..n_frames {
        for rep in 0..UPS {
            let si = f * UPS + rep;
            for hm in 0..HAR_DIM {
                let f_h = f0_frames[f] * (hm as f32 + 1.0);
                let mut r = (f_h / SR) % 1.0;
                if si == 0 {
                    r += rand_ini[hm];
                }
                rad_samples[si * HAR_DIM + hm] = r;
            }
        }
    }
    // Downsample rad to frame rate (linear, align_corners=False), cumsum,
    // scale, upsample phase back to sample rate (SineGen._f02sine trick).
    let rad_frames = resample_series(&rad_samples, HAR_DIM, 1.0 / UPS as f64);
    let mut phase_frames = vec![0f32; rad_frames.len()];
    let mut acc = [0f32; HAR_DIM];
    for f in 0..n_frames {
        for hm in 0..HAR_DIM {
            acc[hm] += rad_frames[f * HAR_DIM + hm];
            phase_frames[f * HAR_DIM + hm] = acc[hm] * std::f32::consts::TAU;
        }
    }
    let phase_frames_scaled: Vec<f32> = phase_frames.iter().map(|v| v * UPS as f32).collect();
    let phase_samples = resample_series(&phase_frames_scaled, HAR_DIM, UPS as f64);
    let mut out = vec![0f32; n_samples];
    for i in 0..n_samples {
        let f0 = f0_frames[i / UPS];
        let uv = if f0 > 10.0 { 1.0 } else { 0.0 };
        let noise_amp = uv * 0.003 + (1.0 - uv) * 0.1 / 3.0;
        let noise = noise_amp * rng.next_gauss();
        let mut merged = lin_b;
        for hm in 0..HAR_DIM {
            let sine = phase_samples[i * HAR_DIM + hm].sin() * 0.1;
            let v = sine * uv + noise;
            merged += lin_w.get(hm).copied().unwrap_or(0.0) * v;
        }
        out[i] = merged.tanh();
    }
    out
}

/// Linear resample of an interleaved multi-channel series by `scale`
/// (PyTorch `F.interpolate(scale_factor, mode="linear")` semantics,
/// align_corners=False). Input is frames x channels row-major.
fn resample_series(src: &[f32], channels: usize, scale: f64) -> Vec<f32> {
    let in_frames = if channels > 0 {
        src.len() / channels
    } else {
        0
    };
    if in_frames == 0 {
        return Vec::new();
    }
    let out_frames = ((in_frames as f64 * scale).floor() as usize).max(1);
    let mut out = vec![0f32; out_frames * channels];
    for i in 0..out_frames {
        let pos = (i as f64 + 0.5) / scale - 0.5;
        let lo = pos.floor();
        let frac = (pos - lo) as f32;
        let l = lo.clamp(0.0, in_frames as f64 - 1.0) as usize;
        let r = (l + 1).min(in_frames - 1);
        for c in 0..channels {
            out[i * channels + c] =
                src[l * channels + c] * (1.0 - frac) + src[r * channels + c] * frac;
        }
    }
    out
}

/// STFT (n_fft=20, hop=5, hann periodic, center reflect-pad 10):
/// returns [mag(11,T); phase(11,T)] concatenated as rows.
fn stft(x: &[f32]) -> Vec<Vec<f32>> {
    const N_FFT: usize = 20;
    const HOP: usize = 5;
    let padded = reflect_pad(x, N_FFT / 2);
    let n_frames = 1 + (padded.len() - N_FFT) / HOP;
    let mut out = vec![vec![0f32; n_frames]; 22];
    let window: Vec<f32> = (0..N_FFT)
        .map(|n| 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / N_FFT as f32).cos())
        .collect();
    for f in 0..n_frames {
        for k in 0..=N_FFT / 2 {
            let (mut re, mut im) = (0f32, 0f32);
            for n in 0..N_FFT {
                let v = padded[f * HOP + n] * window[n];
                let ang = -std::f32::consts::TAU * (k * n) as f32 / N_FFT as f32;
                re += v * ang.cos();
                im += v * ang.sin();
            }
            out[k][f] = (re * re + im * im).sqrt();
            out[11 + k][f] = im.atan2(re);
        }
    }
    out
}

fn istft(mag: &[Vec<f32>], phase: &[Vec<f32>]) -> Vec<f32> {
    const N_FFT: usize = 20;
    const HOP: usize = 5;
    let n_frames = mag.first().map(|r| r.len()).unwrap_or(0);
    let total = n_frames.saturating_sub(1) * HOP + N_FFT;
    let mut buf = vec![0f32; total];
    let mut env = vec![0f32; total];
    let window: Vec<f32> = (0..N_FFT)
        .map(|n| 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / N_FFT as f32).cos())
        .collect();
    for f in 0..n_frames {
        let mut frame = vec![0f32; N_FFT];
        for n in 0..N_FFT {
            let mut re = 0f32;
            let mut im = 0f32;
            for k in 0..N_FFT {
                let (m, p) = if k <= N_FFT / 2 {
                    (mag[k][f], phase[k][f])
                } else {
                    (mag[N_FFT - k][f], -phase[N_FFT - k][f])
                };
                let (sr, si) = (m * p.cos(), m * p.sin());
                let ang = std::f32::consts::TAU * (k * n) as f32 / N_FFT as f32;
                re += sr * ang.cos() - si * ang.sin();
                im += sr * ang.sin() + si * ang.cos();
            }
            frame[n] = re / N_FFT as f32;
        }
        for n in 0..N_FFT {
            let idx = f * HOP + n;
            buf[idx] += frame[n] * window[n];
            env[idx] += window[n] * window[n];
        }
    }
    let mut out: Vec<f32> = buf
        .iter()
        .zip(&env)
        .map(|(s, e)| if *e > 1e-8 { s / e } else { 0.0 })
        .collect();
    // Trim center padding (10 samples each side, reflect pad was 10).
    if out.len() > 20 {
        out.drain(..10);
        out.truncate(out.len() - 10);
    }
    out
}

fn reflect_pad(x: &[f32], pad: usize) -> Vec<f32> {
    if x.is_empty() || pad == 0 {
        return x.to_vec();
    }
    let mut out = Vec::with_capacity(x.len() + 2 * pad);
    for i in 0..pad {
        let idx = (pad - i).min(x.len() - 1);
        out.push(x[idx]);
    }
    out.extend_from_slice(x);
    for i in 1..=pad {
        let idx = (x.len() - 1 - i).min(x.len() - 1);
        out.push(x[idx]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn kokoro_matches_torch_reference_when_present() {
        let pth_path = std::env::var_os("KOKORO_PTH")
            .unwrap_or_else(|| "/tmp/opencode/kokoro/kokoro-v1_0.pth".into());
        let voice_path = std::env::var_os("KOKORO_VOICE")
            .unwrap_or_else(|| "/tmp/opencode/kokoro/af_heart.pt".into());
        let ref_path = std::env::var_os("KOKORO_REF")
            .unwrap_or_else(|| "/tmp/opencode/kokoro/ref_audio.f32".into());
        let (Ok(pth_bytes), Ok(voice_bytes), Ok(ref_bytes)) = (
            std::fs::read(&pth_path),
            std::fs::read(&voice_path),
            std::fs::read(&ref_path),
        ) else {
            eprintln!("skipping: kokoro fixtures not present");
            return;
        };
        let mut map = super::super::pth::load_pth(&pth_bytes).expect("load pth");
        super::super::pth::fold_weight_norm(&mut map);
        let model = KokoroModel::load(map).expect("build model");
        let voice_map = super::super::pth::load_pth(&voice_bytes).expect("load voice");
        let pack: Vec<f32> = voice_map.values().next().expect("pack").data.clone();
        // torch reference: ps = "hɛlˈoʊ wˈɜɹld" (13 chars), tokens below.
        let tokens: Vec<u16> = vec![50, 86, 54, 156, 57, 135, 16, 65, 156, 87, 123, 54, 46];
        let style: Vec<f32> = pack[12 * 256..13 * 256].to_vec();
        let (audio, pred_dur) = model.forward(&tokens, &style, 1.0).expect("forward");
        assert_eq!(
            pred_dur,
            vec![17, 2, 2, 2, 2, 2, 2, 2, 1, 2, 2, 4, 3, 12, 8],
            "predicted durations must match the torch reference"
        );
        let reference: Vec<f32> = ref_bytes
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert_eq!(audio.len(), reference.len(), "waveform length");
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt();
        let (ra, rb) = (rms(&audio), rms(&reference));
        let dot: f32 = audio.iter().zip(&reference).map(|(a, b)| a * b).sum();
        let corr = dot / (ra * rb * audio.len() as f32).sqrt().max(1e-9);
        assert!(corr > 0.5, "corr {corr} rms impl {ra} vs ref {rb}");
        assert!(
            (ra / rb).log2().abs() < 1.0,
            "rms ratio impl {ra} vs ref {rb}"
        );
        // Noise draws differ (torch RNG vs our PRNG), so exact waveform
        // equality is not expected; a correct model still correlates.
        assert!(corr > 0.5, "waveform correlation {corr}");
        let _ = HashMap::<String, Tensor>::new();
    }
}
