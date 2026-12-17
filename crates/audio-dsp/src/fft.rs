use rustfft::{FftDirection, FftPlanner, num_complex::Complex};
use std::sync::Arc;

#[derive(Clone)]
pub struct Fft {
    forward: Arc<dyn rustfft::Fft<f32>>,
    inverse: Arc<dyn rustfft::Fft<f32>>,
    data: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl std::fmt::Debug for Fft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fft").field("len", &self.len()).finish()
    }
}

impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n > 0);
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(n);
        let inverse = planner.plan_fft_inverse(n);
        let scratch = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        Self {
            forward,
            inverse,
            data: vec![Complex::default(); n],
            scratch: vec![Complex::default(); scratch],
        }
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn forward(&mut self, re: &mut [f32], im: &mut [f32]) {
        self.run(re, im, false);
    }

    pub fn inverse(&mut self, re: &mut [f32], im: &mut [f32]) {
        self.run(re, im, true);
    }

    fn run(&mut self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        for (i, v) in self.data.iter_mut().enumerate() {
            *v = Complex::new(re[i], im[i]);
        }
        let plan = if inverse {
            &self.inverse
        } else {
            &self.forward
        };
        plan.process_with_scratch(&mut self.data, &mut self.scratch);
        for (i, v) in self.data.iter().enumerate() {
            re[i] = v.re;
            im[i] = v.im;
        }
    }
}

pub fn hann(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())
        .collect()
}

pub fn fft2(grid: &mut [(f64, f64)], width: usize, height: usize, inverse: bool) {
    assert_eq!(grid.len(), width * height);
    let mut planner = FftPlanner::new();
    let direction = if inverse {
        FftDirection::Inverse
    } else {
        FftDirection::Forward
    };
    let row = planner.plan_fft(width, direction);
    let col = planner.plan_fft(height, direction);
    let mut line = vec![Complex::default(); width.max(height)];
    let mut scratch = vec![
        Complex::default();
        row.get_inplace_scratch_len()
            .max(col.get_inplace_scratch_len())
    ];
    for (plan, count, step, stride) in [(row, height, width, 1), (col, width, 1, width)] {
        let line = &mut line[..plan.len()];
        let scale = if inverse {
            1.0 / line.len() as f64
        } else {
            1.0
        };
        for i in 0..count {
            for (k, value) in line.iter_mut().enumerate() {
                let (re, im) = grid[i * step + k * stride];
                *value = Complex::new(re, im);
            }
            plan.process_with_scratch(&mut *line, &mut scratch);
            for (k, value) in line.iter().enumerate() {
                grid[i * step + k * stride] = (value.re * scale, value.im * scale);
            }
        }
    }
}

/// Shared spectral scratch.
#[derive(Clone, Debug)]
pub struct Spectral {
    fft: Fft,
    pub window: Vec<f32>,
    pub re: Vec<f32>,
    pub im: Vec<f32>,
}

impl Spectral {
    /// `sqrt_window`: use √Hann for analysis and synthesis (sums to a constant at 75 % overlap);
    /// otherwise Hann for both.
    pub fn new(n: usize, sqrt_window: bool) -> Self {
        assert!(n >= 2 && n.is_multiple_of(2));
        let mut window: Vec<_> = hann(n).into_iter().map(|x| x as f32).collect();
        if sqrt_window {
            window.iter_mut().for_each(|w| *w = w.sqrt());
        }
        Spectral {
            fft: Fft::new(n),
            window,
            re: vec![0.0; n],
            im: vec![0.0; n],
        }
    }
    /// Window `input` into re/im and run the forward FFT.
    pub fn analyse(&mut self, input: &[f32]) {
        self.analyse_with(|i| input.get(i).copied().unwrap_or(0.0));
    }

    pub fn analyse_centered(&mut self, input: &[f32], center: usize) {
        let half = self.re.len() / 2;
        let end = input.len().saturating_sub(1);
        self.analyse_with(|i| {
            if end == 0 {
                return input.first().copied().unwrap_or(0.0);
            }
            let period = 2 * end;
            let position =
                (center as isize + i as isize - half as isize).rem_euclid(period as isize) as usize;
            input[if position >= input.len() {
                period - position
            } else {
                position
            }]
        });
    }

    fn analyse_with(&mut self, at: impl Fn(usize) -> f32) {
        for (i, sample) in self.re.iter_mut().enumerate() {
            *sample = at(i) * self.window[i];
        }
        self.im.fill(0.0);
        self.fft.forward(&mut self.re, &mut self.im);
    }

    /// Enforce Hermitian symmetry from bins 0..=n/2, inverse FFT, window, scale and add to `out`.
    pub fn synthesise_add(&mut self, out: &mut [f32], scale: f32) {
        let n = self.re.len();
        self.im[0] = 0.0;
        self.im[n / 2] = 0.0;
        for k in 1..n / 2 {
            self.re[n - k] = self.re[k];
            self.im[n - k] = -self.im[k];
        }
        self.fft.inverse(&mut self.re, &mut self.im);
        for i in 0..n {
            out[i] += self.re[i] * self.window[i] * scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn matches_naive_dft_and_round_trips() {
        let n = 64;
        let mut fft = Fft::new(n);
        let x: Vec<f32> = (0..n).map(|i| ((i * 7 % 13) as f32 - 6.0) / 6.0).collect();
        let mut re = x.clone();
        let mut im = vec![0.0; n];
        fft.forward(&mut re, &mut im);
        for k in 0..n {
            let (mut r, mut i) = (0.0f64, 0.0f64);
            for (t, &v) in x.iter().enumerate() {
                let a = -2.0 * PI * (k * t) as f64 / n as f64;
                r += v as f64 * a.cos();
                i += v as f64 * a.sin();
            }
            assert!((re[k] as f64 - r).abs() < 1e-4, "re {k}");
            assert!((im[k] as f64 - i).abs() < 1e-4, "im {k}");
        }
        fft.inverse(&mut re, &mut im);
        for t in 0..n {
            assert!((re[t] / n as f32 - x[t]).abs() < 1e-5);
            assert!((im[t] / n as f32).abs() < 1e-5);
        }
    }
}
