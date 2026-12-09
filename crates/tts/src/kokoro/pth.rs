//! Minimal reader for PyTorch `.pth` checkpoint files (a zip of one pickle
//! plus raw tensor storages), enough to load Kokoro-82M weights without
//! torch. Only the pickle opcode subset `torch.save` emits for state dicts
//! is supported; anything else is a hard error, never a silent misread.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct PthTensor {
    pub shape: Vec<usize>,
    pub data: Vec<f32>,
}

#[derive(Debug, thiserror::Error)]
pub enum PthError {
    #[error("bad zip archive: {0}")]
    Zip(String),
    #[error("unsupported pickle opcode {0}")]
    Opcode(String),
    #[error("malformed checkpoint: {0}")]
    Malformed(String),
}

type Result<T> = std::result::Result<T, PthError>;

/// Load a torch.save archive into name -> tensor (f32, contiguous row-major).
/// Weight-norm parametrizations (`weight_g`/`weight_v` pairs) are folded by
/// [`fold_weight_norm`].
pub fn load_pth(bytes: &[u8]) -> Result<HashMap<String, PthTensor>> {
    let files = read_zip(bytes)?;
    let pkl_name = files
        .keys()
        .find(|n| n.ends_with(".pkl"))
        .ok_or_else(|| PthError::Malformed("no .pkl entry".into()))?
        .clone();
    let prefix = pkl_name
        .split('/')
        .next()
        .ok_or_else(|| PthError::Malformed("entry without prefix".into()))?
        .to_string();
    let pkl = files
        .get(&pkl_name)
        .ok_or_else(|| PthError::Malformed("missing pickle".into()))?;
    let top = vm::run(pkl)?;
    let mut out: HashMap<String, PthTensor> = HashMap::new();
    collect(&prefix, &files, &top, String::new(), &mut out)?;
    Ok(out)
}

/// Fold `weight_norm` parametrizations: for each `{p}.weight_v` with a
/// sibling `{p}.weight_g`, replace both with `{p}.weight = g * v / ||v||`
/// (norm over every dim except dim 0, per output channel).
pub fn fold_weight_norm(map: &mut HashMap<String, PthTensor>) {
    let v_keys: Vec<String> = map
        .keys()
        .filter(|k| k.ends_with(".weight_v"))
        .cloned()
        .collect();
    for vk in v_keys {
        let prefix = vk.strip_suffix(".weight_v").unwrap_or(&vk).to_string();
        let gk = format!("{prefix}.weight_g");
        let Some(g) = map.remove(&gk) else { continue };
        let Some(v) = map.remove(&vk) else { continue };
        if v.shape.is_empty() || g.data.is_empty() {
            continue;
        }
        let out_dim = v.shape[0];
        let per_out = v.data.len() / out_dim.max(1);
        let mut data = v.data.clone();
        for o in 0..out_dim.min(g.data.len()) {
            let norm: f32 = data[o * per_out..(o + 1) * per_out]
                .iter()
                .map(|x| x * x)
                .sum::<f32>()
                .sqrt();
            let scale = if norm > 0.0 { g.data[o] / norm } else { 0.0 };
            for x in &mut data[o * per_out..(o + 1) * per_out] {
                *x *= scale;
            }
        }
        map.insert(
            format!("{prefix}.weight"),
            PthTensor {
                shape: v.shape,
                data,
            },
        );
    }
}

fn collect(
    prefix: &str,
    files: &HashMap<String, Vec<u8>>,
    v: &Val,
    path: String,
    out: &mut HashMap<String, PthTensor>,
) -> Result<()> {
    match v {
        Val::Tensor(t) => {
            let entry = files
                .get(&format!("{prefix}/data/{}", t.storage_id))
                .ok_or_else(|| {
                    PthError::Malformed(format!("missing storage {}", t.storage_id))
                })?;
            let numel: usize = t.shape.iter().product();
            let start = t.offset * 4;
            let end = start + numel * 4;
            if end > entry.len() {
                return Err(PthError::Malformed(format!(
                    "tensor {path} exceeds its storage"
                )));
            }
            let mut raw = Vec::with_capacity(numel);
            for chunk in entry[start..end].chunks_exact(4) {
                raw.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
            }
            let data = if is_contiguous(&t.shape, &t.stride) {
                raw
            } else {
                gather(&raw, &t.shape, &t.stride, numel)
            };
            out.insert(
                path,
                PthTensor {
                    shape: t.shape.clone(),
                    data,
                },
            );
            Ok(())
        }
        Val::Dict(pairs) => {
            for (k, sub) in pairs {
                let Val::Str(key) = k else { continue };
                let joined = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                let joined = joined.replacen(".module.", ".", 1);
                collect(prefix, files, sub, joined, out)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn gather(raw: &[f32], shape: &[usize], stride: &[usize], numel: usize) -> Vec<f32> {
    let mut out = vec![0f32; numel];
    let mut idx = vec![0usize; shape.len()];
    for (flat, slot) in out.iter_mut().enumerate() {
        let mut rem = flat;
        for dim in (0..shape.len()).rev() {
            idx[dim] = rem % shape[dim];
            rem /= shape[dim];
        }
        let mut src = 0usize;
        for dim in 0..shape.len() {
            src += idx[dim] * stride[dim];
        }
        *slot = raw[src];
    }
    out
}

fn is_contiguous(shape: &[usize], stride: &[usize]) -> bool {
    if shape.len() != stride.len() {
        return false;
    }
    let mut expected = 1usize;
    for i in (0..shape.len()).rev() {
        if shape[i] == 1 {
            continue;
        }
        if stride[i] != expected {
            return false;
        }
        expected *= shape[i];
    }
    true
}

/// Minimal zip reader for the stored (uncompressed) entries `torch.save`
/// writes. Returns entry name -> bytes.
fn read_zip(bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>> {
    let eocd = find_eocd(bytes)?;
    let total = u16_at(bytes, eocd + 10)? as usize;
    let cd_offset = u32_at(bytes, eocd + 16)? as usize;
    let mut out = HashMap::new();
    let mut pos = cd_offset;
    for _ in 0..total {
        if sig(bytes, pos)? != 0x0201_4b50 {
            return Err(PthError::Zip("bad central directory".into()));
        }
        let method = u16_at(bytes, pos + 10)?;
        let comp_size = u32_at(bytes, pos + 20)? as usize;
        let name_len = u16_at(bytes, pos + 28)? as usize;
        let extra_len = u16_at(bytes, pos + 30)? as usize;
        let comment_len = u16_at(bytes, pos + 32)? as usize;
        let local_off = u32_at(bytes, pos + 42)? as usize;
        let name = str_at(bytes, pos + 46, name_len)?;
        if method != 0 {
            return Err(PthError::Zip(format!(
                "compressed entry {name} unsupported"
            )));
        }
        if sig(bytes, local_off)? != 0x0403_4b50 {
            return Err(PthError::Zip("bad local header".into()));
        }
        let l_name = u16_at(bytes, local_off + 26)? as usize;
        let l_extra = u16_at(bytes, local_off + 28)? as usize;
        let data_start = local_off + 30 + l_name + l_extra;
        let data_end = data_start + comp_size;
        if data_end > bytes.len() {
            return Err(PthError::Zip("entry overruns archive".into()));
        }
        out.insert(name.to_string(), bytes[data_start..data_end].to_vec());
        pos += 46 + name_len + extra_len + comment_len;
    }
    Ok(out)
}

fn find_eocd(bytes: &[u8]) -> Result<usize> {
    if bytes.len() < 22 {
        return Err(PthError::Zip("archive too small".into()));
    }
    let start = bytes.len().saturating_sub(22 + 65536);
    let mut i = bytes.len() - 22;
    loop {
        if sig(bytes, i)? == 0x0605_4b50 {
            return Ok(i);
        }
        if i == start {
            return Err(PthError::Zip("no end-of-central-directory".into()));
        }
        i -= 1;
    }
}

fn sig(bytes: &[u8], at: usize) -> Result<u32> {
    u32_at(bytes, at)
}
fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    let s = bytes
        .get(at..at + 2)
        .ok_or_else(|| PthError::Zip("truncated".into()))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    let s = bytes
        .get(at..at + 4)
        .ok_or_else(|| PthError::Zip("truncated".into()))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn str_at<'a>(bytes: &'a [u8], at: usize, len: usize) -> Result<&'a str> {
    let s = bytes
        .get(at..at + len)
        .ok_or_else(|| PthError::Zip("truncated name".into()))?;
    std::str::from_utf8(s).map_err(|_| PthError::Zip("non-utf8 entry name".into()))
}

#[derive(Debug, Clone)]
struct TensorRec {
    storage_id: String,
    offset: usize,
    shape: Vec<usize>,
    stride: Vec<usize>,
}

#[derive(Debug, Clone)]
enum Val {
    Null,
    Mark,
    Bool(bool),
    Int(i64),
    Str(String),
    Tuple(Vec<Val>),
    Dict(Vec<(Val, Val)>),
    List(Vec<Val>),
    Tensor(TensorRec),
    Storage(String),
    Callable(&'static str),
}

mod vm {
    use super::*;

    struct Reader<'a> {
        buf: &'a [u8],
        pos: usize,
    }
    impl<'a> Reader<'a> {
        fn byte(&mut self) -> Result<u8> {
            let b = *self
                .buf
                .get(self.pos)
                .ok_or_else(|| PthError::Malformed("pickle truncated".into()))?;
            self.pos += 1;
            Ok(b)
        }
        fn take(&mut self, n: usize) -> Result<&'a [u8]> {
            let s = self
                .buf
                .get(self.pos..self.pos + n)
                .ok_or_else(|| PthError::Malformed("pickle truncated".into()))?;
            self.pos += n;
            Ok(s)
        }
        fn u16(&mut self) -> Result<u16> {
            let s = self.take(2)?;
            Ok(u16::from_le_bytes([s[0], s[1]]))
        }
        fn u32(&mut self) -> Result<u32> {
            let s = self.take(4)?;
            Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        }
        fn i32(&mut self) -> Result<i32> {
            let s = self.take(4)?;
            Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        }
        fn line(&mut self) -> Result<String> {
            let start = self.pos;
            while self.byte()? != b'\n' {}
            std::str::from_utf8(&self.buf[start..self.pos - 1])
                .map(str::to_string)
                .map_err(|_| PthError::Malformed("bad pickle string".into()))
        }
    }

    pub fn run(buf: &[u8]) -> Result<Val> {
        let mut r = Reader { buf, pos: 0 };
        let mut stack: Vec<Val> = Vec::new();
        let mut memo: Vec<Val> = Vec::new();
        loop {
            match r.byte()? {
                b'\x80' => {
                    let _ = r.byte()?;
                }
                b'.' => {
                    return stack
                        .pop()
                        .ok_or_else(|| PthError::Malformed("empty stack at STOP".into()));
                }
                b'c' => {
                    let module = r.line()?;
                    let name = r.line()?;
                    let class: &'static str = match name.as_str() {
                        "OrderedDict" => "ordered_dict",
                        "_rebuild_tensor_v2" | "_rebuild_tensor" => "rebuild_tensor",
                        "_rebuild_parameter" => "rebuild_parameter",
                        "FloatStorage" => "float_storage",
                        _ => {
                            return Err(PthError::Opcode(format!(
                                "global {module}.{name}"
                            )))
                        }
                    };
                    stack.push(Val::Callable(class));
                }
                b'N' => stack.push(Val::Null),
                b'\x88' => stack.push(Val::Bool(true)),
                b'\x89' => stack.push(Val::Bool(false)),
                b'K' => stack.push(Val::Int(r.byte()? as i64)),
                b'M' => stack.push(Val::Int(r.u16()? as i64)),
                b'J' => stack.push(Val::Int(r.i32()? as i64)),
                b'X' => {
                    let len = r.u32()? as usize;
                    let s = r.take(len)?;
                    let text = std::str::from_utf8(s)
                        .map_err(|_| PthError::Malformed("bad BINUNICODE".into()))?
                        .to_string();
                    stack.push(Val::Str(text));
                }
                b'\x8c' => {
                    let len = r.byte()? as usize;
                    let s = r.take(len)?;
                    let text = std::str::from_utf8(s)
                        .map_err(|_| PthError::Malformed("bad SHORT_BINUNICODE".into()))?
                        .to_string();
                    stack.push(Val::Str(text));
                }
                b')' => stack.push(Val::Tuple(Vec::new())),
                b']' => stack.push(Val::List(Vec::new())),
                b'}' => stack.push(Val::Dict(Vec::new())),
                b'(' => stack.push(Val::Mark),
                b't' => {
                    let items = pop_mark(&mut stack)?;
                    stack.push(Val::Tuple(items));
                }
                b'l' => {
                    let items = pop_mark(&mut stack)?;
                    stack.push(Val::List(items));
                }
                b'\x85' => {
                    let a = pop1(&mut stack)?;
                    stack.push(Val::Tuple(vec![a]));
                }
                b'\x86' => {
                    let b = pop1(&mut stack)?;
                    let a = pop1(&mut stack)?;
                    stack.push(Val::Tuple(vec![a, b]));
                }
                b'\x87' => {
                    let c = pop1(&mut stack)?;
                    let b = pop1(&mut stack)?;
                    let a = pop1(&mut stack)?;
                    stack.push(Val::Tuple(vec![a, b, c]));
                }
                b'a' => {
                    let item = pop1(&mut stack)?;
                    match stack.last_mut() {
                        Some(Val::List(items)) => items.push(item),
                        _ => return Err(PthError::Malformed("APPEND without list".into())),
                    }
                }
                b'e' => {
                    let items = pop_mark(&mut stack)?;
                    match stack.last_mut() {
                        Some(Val::List(list)) => list.extend(items),
                        _ => return Err(PthError::Malformed("APPENDS without list".into())),
                    }
                }
                b's' => {
                    let value = pop1(&mut stack)?;
                    let key = pop1(&mut stack)?;
                    match stack.last_mut() {
                        Some(Val::Dict(pairs)) => dict_set(pairs, key, value),
                        _ => return Err(PthError::Malformed("SETITEM without dict".into())),
                    }
                }
                b'u' => {
                    let items = pop_mark(&mut stack)?;
                    match stack.last_mut() {
                        Some(Val::Dict(pairs)) => {
                            for pair in items.chunks_exact(2) {
                                dict_set(pairs, pair[0].clone(), pair[1].clone());
                            }
                        }
                        _ => return Err(PthError::Malformed("SETITEMS without dict".into())),
                    }
                }
                b'h' => {
                    let idx = r.byte()? as usize;
                    stack.push(get_memo(&memo, idx)?);
                }
                b'j' => {
                    let idx = r.u32()? as usize;
                    stack.push(get_memo(&memo, idx)?);
                }
                b'q' => {
                    let idx = r.byte()? as usize;
                    put_memo(&mut memo, idx, stack.last().cloned())?;
                }
                b'r' => {
                    let idx = r.u32()? as usize;
                    put_memo(&mut memo, idx, stack.last().cloned())?;
                }
                b'Q' => {
                    let pid = pop1(&mut stack)?;
                    let id = match &pid {
                        Val::Tuple(items) => items
                            .iter()
                            .find_map(|v| match v {
                                Val::Str(s) if s.chars().all(|c| c.is_ascii_digit()) => {
                                    Some(s.clone())
                                }
                                _ => None,
                            })
                            .ok_or_else(|| {
                                PthError::Malformed("persistent id without storage id".into())
                            })?,
                        Val::Str(s) => s.clone(),
                        _ => {
                            return Err(PthError::Malformed(
                                "persistent id is not a tuple".into(),
                            ))
                        }
                    };
                    stack.push(Val::Storage(id));
                }
                b'P' => {
                    let id = r.line()?;
                    stack.push(Val::Storage(id));
                }
                b'b' => {
                    let _state = pop1(&mut stack)?;
                    let obj = pop1(&mut stack)?;
                    stack.push(obj);
                }
                b'R' => {
                    let args = pop1(&mut stack)?;
                    let callable = pop1(&mut stack)?;
                    let Val::Tuple(args) = args else {
                        return Err(PthError::Malformed("REDUCE args not tuple".into()));
                    };
                    let out = call(&callable, args)?;
                    stack.push(out);
                }
                other => {
                    return Err(PthError::Opcode(format!("byte {other:#x}")));
                }
            }
        }
    }

    fn call(callable: &Val, args: Vec<Val>) -> Result<Val> {
        let Val::Callable(name) = callable else {
            return Err(PthError::Malformed("REDUCE callable is not callable".into()));
        };
        match *name {
            "ordered_dict" => Ok(Val::Dict(Vec::new())),
            "rebuild_parameter" => args
                .into_iter()
                .next()
                .ok_or_else(|| PthError::Malformed("parameter without data".into())),
            "rebuild_tensor" => {
                let storage_id = match args.first() {
                    Some(Val::Storage(id)) => id.clone(),
                    other => {
                        return Err(PthError::Malformed(format!(
                            "tensor without storage ref: {other:?}"
                        )))
                    }
                };
                let offset = match args.get(1) {
                    Some(Val::Int(n)) => *n as usize,
                    _ => 0,
                };
                let ints = |v: Option<&Val>| -> Result<Vec<usize>> {
                    match v {
                        Some(Val::Tuple(items)) => items
                            .iter()
                            .map(|i| match i {
                                Val::Int(n) if *n >= 0 => Ok(*n as usize),
                                _ => Err(PthError::Malformed("bad tensor shape".into())),
                            })
                            .collect(),
                        _ => Err(PthError::Malformed("tensor shape missing".into())),
                    }
                };
                Ok(Val::Tensor(TensorRec {
                    storage_id,
                    offset,
                    shape: ints(args.get(2))?,
                    stride: ints(args.get(3))?,
                }))
            }
            other => Err(PthError::Opcode(format!("callable {other}"))),
        }
    }

    fn pop1(stack: &mut Vec<Val>) -> Result<Val> {
        stack
            .pop()
            .ok_or_else(|| PthError::Malformed("stack underflow".into()))
    }
    fn pop_mark(stack: &mut Vec<Val>) -> Result<Vec<Val>> {
        let mut items = Vec::new();
        loop {
            match stack.pop() {
                Some(Val::Mark) => {
                    items.reverse();
                    return Ok(items);
                }
                Some(v) => items.push(v),
                None => return Err(PthError::Malformed("MARK not found".into())),
            }
        }
    }
    fn get_memo(memo: &[Val], idx: usize) -> Result<Val> {
        memo.get(idx)
            .cloned()
            .ok_or_else(|| PthError::Malformed(format!("memo {idx} missing")))
    }
    fn put_memo(memo: &mut Vec<Val>, idx: usize, v: Option<Val>) -> Result<()> {
        let v = v.ok_or_else(|| PthError::Malformed("memo put on empty stack".into()))?;
        if memo.len() <= idx {
            memo.resize(idx + 1, Val::Null);
        }
        memo[idx] = v;
        Ok(())
    }
    fn dict_set(pairs: &mut Vec<(Val, Val)>, key: Val, value: Val) {
        if let Some(slot) = pairs.iter_mut().find(|(k, _)| vals_eq(k, &key)) {
            slot.1 = value;
        } else {
            pairs.push((key, value));
        }
    }
    fn vals_eq(a: &Val, b: &Val) -> bool {
        match (a, b) {
            (Val::Str(x), Val::Str(y)) => x == y,
            (Val::Int(x), Val::Int(y)) => x == y,
            (Val::Bool(x), Val::Bool(y)) => x == y,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_kokoro_checkpoint_when_present() {
        let path = std::env::var_os("KOKORO_PTH")
            .unwrap_or_else(|| "/tmp/opencode/kokoro/kokoro-v1_0.pth".into());
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping: {path:?} not present");
            return;
        };
        let mut map = load_pth(&bytes).expect("load kokoro pth");
        assert_eq!(map.len(), 548, "tensor count");
        let emb = map
            .get("bert.embeddings.word_embeddings.weight")
            .expect("word emb");
        assert_eq!(emb.shape, vec![178, 128]);
        assert_eq!(emb.data.len(), 178 * 128);
        fold_weight_norm(&mut map);
        let conv = map.get("text_encoder.cnn.0.0.weight").expect("folded conv");
        assert_eq!(conv.shape, vec![512, 512, 5]);
        assert!(map.contains_key("decoder.generator.conv_post.weight"));
        assert!(!map.contains_key("decoder.generator.conv_post.weight_v"));
    }

    #[test]
    fn loads_voice_pack_when_present() {
        let path = std::env::var_os("KOKORO_VOICE")
            .unwrap_or_else(|| "/tmp/opencode/kokoro/af_heart.pt".into());
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping: {path:?} not present");
            return;
        };
        let map = load_pth(&bytes).expect("load voice pack");
        assert_eq!(map.len(), 1);
        let t = map.values().next().expect("tensor");
        assert_eq!(t.data.len(), 510 * 256);
        assert_eq!(t.shape[0], 510);
    }
}
