//! # Guppy Multiple Moving Average (GMMA)
//!
//! Twelve EMAs in two groups (Daryl Guppy):
//!
//! | Group | Periods |
//! |-------|---------|
//! | Short / trader | 3, 5, 8, 10, 12, 15 |
//! | Long / investor | 30, 35, 40, 45, 50, 60 |
//!
//! Compression (lines bunched) vs expansion (lines fanned) of each group, and whether
//! the short group sits above or below the long group, are **your** strategy rules.
//! This crate returns the twelve EMA values (and optional group extrema).
//!
//! Warm-up: each EMA is `None` until its own period fills (same seed as [`super::ema`]).
//! The longest lookback (60 by default) is the last line to appear.
//!
//! ```
//! use finance_solution::stocks::ta::{gmma, GmmaParams};
//! let closes: Vec<f64> = (1..=80).map(|x| 100.0 + x as f64 * 0.1).collect();
//! let s = gmma(&closes, GmmaParams::standard()).unwrap();
//! assert_eq!(s.short[0].len(), closes.len());
//! assert!(s.short[0][2].is_some()); // EMA-3
//! assert!(s.long[5][59].is_some()); // EMA-60
//! assert!(s.long[5][58].is_none());
//! ```

use crate::stocks::ta::common::validate_series;
use crate::stocks::ta::moving_average::EmaState;
use crate::util::error::{require_finite, FinanceResult};
use crate::util::primitives::PeriodLength;

/// GMMA period packs. Default is Guppy's classic 3–15 / 30–60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GmmaParams {
    pub short: [usize; 6],
    pub long: [usize; 6],
}

impl GmmaParams {
    pub const fn new(short: [usize; 6], long: [usize; 6]) -> Self {
        Self { short, long }
    }

    /// Classic GMMA: short `[3, 5, 8, 10, 12, 15]`, long `[30, 35, 40, 45, 50, 60]`.
    pub const fn standard() -> Self {
        Self {
            short: [3, 5, 8, 10, 12, 15],
            long: [30, 35, 40, 45, 50, 60],
        }
    }
}

/// Validated GMMA config (every period ≥ 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedGmma {
    params: GmmaParams,
}

impl ValidatedGmma {
    pub fn new(params: GmmaParams) -> FinanceResult<Self> {
        for &p in params.short.iter().chain(params.long.iter()) {
            PeriodLength::new(p)?;
        }
        Ok(Self { params })
    }

    pub fn params(self) -> GmmaParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<GmmaSeries> {
        gmma(closes, self.params)
    }
}

/// One bar of twelve EMAs (index 0 = fastest in that group).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GmmaBarOutput {
    pub short: [Option<f64>; 6],
    pub long: [Option<f64>; 6],
}

impl GmmaBarOutput {
    /// `max − min` of defined short EMAs (`None` until all six shorts are live).
    pub fn short_width(self) -> Option<f64> {
        width(self.short)
    }

    /// `max − min` of defined long EMAs (`None` until all six longs are live).
    pub fn long_width(self) -> Option<f64> {
        width(self.long)
    }
}

fn width(xs: [Option<f64>; 6]) -> Option<f64> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for x in xs {
        let v = x?;
        min = min.min(v);
        max = max.max(v);
    }
    Some(max - min)
}

/// Batch GMMA: each column is one EMA, length = input length, warm-up `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct GmmaSeries {
    pub short: [Vec<Option<f64>>; 6],
    pub long: [Vec<Option<f64>>; 6],
    pub params: GmmaParams,
}

impl GmmaSeries {
    pub fn last(&self) -> Option<GmmaBarOutput> {
        let n = self.short[0].len();
        if n == 0 {
            return None;
        }
        let i = n - 1;
        Some(GmmaBarOutput {
            short: std::array::from_fn(|k| self.short[k][i]),
            long: std::array::from_fn(|k| self.long[k][i]),
        })
    }
}

/// Incremental GMMA (twelve [`EmaState`]s).
#[derive(Clone, Debug)]
pub struct GmmaState {
    params: GmmaParams,
    short: [EmaState; 6],
    long: [EmaState; 6],
    last: Option<GmmaBarOutput>,
}

impl GmmaState {
    pub fn new(params: GmmaParams) -> FinanceResult<Self> {
        let _ = ValidatedGmma::new(params)?;
        Ok(Self {
            params,
            short: [
                EmaState::new(params.short[0])?,
                EmaState::new(params.short[1])?,
                EmaState::new(params.short[2])?,
                EmaState::new(params.short[3])?,
                EmaState::new(params.short[4])?,
                EmaState::new(params.short[5])?,
            ],
            long: [
                EmaState::new(params.long[0])?,
                EmaState::new(params.long[1])?,
                EmaState::new(params.long[2])?,
                EmaState::new(params.long[3])?,
                EmaState::new(params.long[4])?,
                EmaState::new(params.long[5])?,
            ],
            last: None,
        })
    }

    pub fn from_history(params: GmmaParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> GmmaParams {
        self.params
    }

    pub fn reset(&mut self) {
        for s in &mut self.short {
            s.reset();
        }
        for s in &mut self.long {
            s.reset();
        }
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<GmmaBarOutput>> {
        require_finite("close", close)?;
        let mut short = [None; 6];
        let mut long = [None; 6];
        for i in 0..6 {
            short[i] = self.short[i].push(close)?;
            long[i] = self.long[i].push(close)?;
        }
        let out = GmmaBarOutput { short, long };
        self.last = Some(out);
        Ok(Some(out))
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<Option<GmmaBarOutput>>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<GmmaBarOutput> {
        self.last
    }
}

/// Batch GMMA through [`GmmaState`] (batch = stream).
pub fn gmma(closes: &[f64], params: GmmaParams) -> FinanceResult<GmmaSeries> {
    let mut st = GmmaState::new(params)?;
    let bars = st.push_bars(closes)?;
    let n = closes.len();
    let mut short: [Vec<Option<f64>>; 6] = std::array::from_fn(|_| vec![None; n]);
    let mut long: [Vec<Option<f64>>; 6] = std::array::from_fn(|_| vec![None; n]);
    for (i, bar) in bars.into_iter().enumerate() {
        if let Some(b) = bar {
            for k in 0..6 {
                short[k][i] = b.short[k];
                long[k][i] = b.long[k];
            }
        }
    }
    Ok(GmmaSeries {
        short,
        long,
        params,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::ta::ema;
    use crate::util::error::FinanceError;

    #[test]
    fn shorts_match_public_ema() {
        let closes: Vec<f64> = (1..=80).map(|x| 50.0 + (x as f64).sin()).collect();
        let p = GmmaParams::standard();
        let g = gmma(&closes, p).unwrap();
        for k in 0..6 {
            let e = ema(&closes, p.short[k]).unwrap();
            for i in 0..closes.len() {
                match (g.short[k][i], e[i]) {
                    (None, None) => {}
                    (Some(a), Some(b)) => assert!((a - b).abs() < 1e-12, "k={k} i={i}"),
                    other => panic!("mismatch k={k} i={i}: {other:?}"),
                }
            }
        }
    }

    #[test]
    fn rejects_zero_period() {
        let mut p = GmmaParams::standard();
        p.short[0] = 0;
        assert!(GmmaState::new(p).is_err());
        assert!(matches!(
            gmma(&[1.0, 2.0, 3.0], p),
            Err(FinanceError::InvalidPeriod { .. })
        ));
    }

    #[test]
    fn batch_eq_stream() {
        let closes: Vec<f64> = (1..=70).map(|x| 100.0 + x as f64 * 0.2).collect();
        let p = GmmaParams::standard();
        let batch = gmma(&closes, p).unwrap();
        let mut st = GmmaState::new(p).unwrap();
        for (i, &c) in closes.iter().enumerate() {
            let bar = st.push(c).unwrap().unwrap();
            for k in 0..6 {
                assert_eq!(bar.short[k], batch.short[k][i]);
                assert_eq!(bar.long[k], batch.long[k][i]);
            }
        }
    }
}
