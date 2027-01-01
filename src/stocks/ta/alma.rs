//! # Arnaud Legoux Moving Average (ALMA)
//!
//! Gaussian-weighted moving average:
//!
//! ```text
//! m     = offset * (period − 1)
//! s     = period / sigma
//! w[i]  = exp( −(i − m)² / (2 s²) )     // i = 0 oldest … period−1 newest
//! ALMA  = Σ w[i] P[i] / Σ w[i]
//! ```
//!
//! Default **period 9**, **offset 0.85**, **sigma 6**. Offset must be in `[0, 1]`; sigma `> 0`.
//!
//! ```
//! use finance_solution::stocks::ta::{alma, AlmaParams};
//! let c: Vec<f64> = (1..=20).map(|x| x as f64).collect();
//! let s = alma(&c, AlmaParams::standard()).unwrap();
//! assert!(s[7].is_none());
//! assert!(s[8].is_some());
//! ```

use crate::stocks::ta::common::validate_series;
use crate::stocks::ta::ring::RingF64;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;

/// ALMA parameter pack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlmaParams {
    pub period: usize,
    /// Peak of the Gaussian as a fraction of the window (`0` = oldest, `1` = newest).
    pub offset: f64,
    /// Width of the Gaussian (`period / sigma`).
    pub sigma: f64,
}

impl AlmaParams {
    pub const fn new(period: usize, offset: f64, sigma: f64) -> Self {
        Self {
            period,
            offset,
            sigma,
        }
    }

    /// Common `(9, 0.85, 6)`.
    pub const fn standard() -> Self {
        Self::new(9, 0.85, 6.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidatedAlma {
    params: AlmaParams,
}

impl ValidatedAlma {
    pub fn new(params: AlmaParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        require_finite("offset", params.offset)?;
        require_finite("sigma", params.sigma)?;
        if !(0.0..=1.0).contains(&params.offset) {
            return Err(FinanceError::Unsolvable {
                message: "ALMA offset must be in [0, 1]",
            });
        }
        if params.sigma <= 0.0 {
            return Err(FinanceError::Unsolvable {
                message: "ALMA sigma must be positive",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> AlmaParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<Vec<Option<f64>>> {
        alma_validated(closes, self)
    }
}

/// Incremental ALMA.
#[derive(Clone, Debug)]
pub struct AlmaState {
    params: AlmaParams,
    ring: RingF64,
    weights: Vec<f64>,
    weight_sum: f64,
}

impl AlmaState {
    pub fn new(params: AlmaParams) -> FinanceResult<Self> {
        let v = ValidatedAlma::new(params)?;
        let p = v.params;
        let m = p.offset * (p.period as f64 - 1.0);
        let s = p.period as f64 / p.sigma;
        let mut weights = Vec::with_capacity(p.period);
        let mut weight_sum = 0.0;
        for i in 0..p.period {
            let d = i as f64 - m;
            let w = (-(d * d) / (2.0 * s * s)).exp();
            weights.push(w);
            weight_sum += w;
        }
        Ok(Self {
            params: p,
            ring: RingF64::with_capacity(p.period),
            weights,
            weight_sum,
        })
    }

    pub fn from_history(params: AlmaParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> AlmaParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.ring.clear();
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        require_finite("close", close)?;
        let _ = self.ring.push(close);
        Ok(self.last())
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<Option<f64>>> {
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        if !self.ring.is_full() {
            return None;
        }
        let mut num = 0.0;
        for i in 0..self.params.period {
            num += self.weights[i] * self.ring.get_chronological(i);
        }
        Some(num / self.weight_sum)
    }
}

pub fn alma(closes: &[f64], params: AlmaParams) -> FinanceResult<Vec<Option<f64>>> {
    ValidatedAlma::new(params)?.compute(closes)
}

fn alma_validated(closes: &[f64], eng: ValidatedAlma) -> FinanceResult<Vec<Option<f64>>> {
    validate_series("close", closes)?;
    let mut st = AlmaState::new(eng.params)?;
    st.push_bars(closes)
}

pub fn alma_last(closes: &[f64], params: AlmaParams) -> FinanceResult<Option<f64>> {
    validate_series("close", closes)?;
    let mut st = AlmaState::new(params)?;
    for &c in closes {
        st.push(c)?;
    }
    Ok(st.last())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_series_equals_price() {
        let c = vec![12.5; 15];
        let s = alma(&c, AlmaParams::standard()).unwrap();
        assert!((s[14].unwrap() - 12.5).abs() < 1e-12);
    }

    #[test]
    fn offset_one_weights_newest() {
        // offset 1 puts the Gaussian peak on the newest bar
        let c = [1.0, 2.0, 3.0, 10.0];
        let s = alma(&c, AlmaParams::new(4, 1.0, 6.0)).unwrap();
        let v = s[3].unwrap();
        assert!(v > 6.0, "alma={v}");
    }

    #[test]
    fn bad_offset_err() {
        assert!(AlmaState::new(AlmaParams::new(9, 1.5, 6.0)).is_err());
        assert!(AlmaState::new(AlmaParams::new(9, 0.85, 0.0)).is_err());
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..30).map(|i| 20.0 + (i as f64).sin()).collect();
        let p = AlmaParams::standard();
        let batch = alma(&c, p).unwrap();
        let mut st = AlmaState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch, streamed);
    }
}
