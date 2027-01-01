//! # McGinley Dynamic
//!
//! Adaptive smoother that speeds up when price pulls away from the line:
//!
//! ```text
//! MD_t = MD_{t−1} + (P_t − MD_{t−1}) / (N * (P_t / MD_{t−1})⁴)
//! ```
//!
//! Seed: first close. Default **period 14**. If the prior MD is 0, or the update is
//! non-finite (possible when price crosses zero), the line resets to the current close.
//!
//! ```
//! use finance_solution::stocks::ta::{mcginley, McGinleyParams};
//! let c = [10.0, 11.0, 12.0];
//! let s = mcginley(&c, McGinleyParams::period_14()).unwrap();
//! assert_eq!(s[0], Some(10.0));
//! assert!(s[2].unwrap() > 10.0 && s[2].unwrap() < 12.0);
//! ```

use crate::stocks::ta::common::validate_series;
use crate::util::error::{require_finite, FinanceResult};
use crate::util::primitives::PeriodLength;

/// McGinley lookback pack (`N` in the denominator).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct McGinleyParams {
    pub period: usize,
}

impl McGinleyParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    pub const fn period_14() -> Self {
        Self { period: 14 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedMcGinley {
    params: McGinleyParams,
}

impl ValidatedMcGinley {
    pub fn new(params: McGinleyParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> McGinleyParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<Vec<Option<f64>>> {
        mcginley_validated(closes, self)
    }
}

/// Incremental McGinley Dynamic.
#[derive(Clone, Debug)]
pub struct McGinleyState {
    params: McGinleyParams,
    value: Option<f64>,
}

impl McGinleyState {
    pub fn new(params: McGinleyParams) -> FinanceResult<Self> {
        let _ = ValidatedMcGinley::new(params)?;
        Ok(Self {
            params,
            value: None,
        })
    }

    pub fn from_history(params: McGinleyParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> McGinleyParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.value = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        require_finite("close", close)?;
        let next = match self.value {
            None => close,
            Some(0.0) => close,
            Some(md) => {
                let ratio = close / md;
                let denom = self.params.period as f64 * ratio.powi(4);
                if denom == 0.0 || !denom.is_finite() {
                    close
                } else {
                    let stepped = md + (close - md) / denom;
                    if stepped.is_finite() {
                        stepped
                    } else {
                        close
                    }
                }
            }
        };
        self.value = Some(next);
        Ok(Some(next))
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<Option<f64>>> {
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        self.value
    }
}

pub fn mcginley(closes: &[f64], params: McGinleyParams) -> FinanceResult<Vec<Option<f64>>> {
    ValidatedMcGinley::new(params)?.compute(closes)
}

fn mcginley_validated(closes: &[f64], eng: ValidatedMcGinley) -> FinanceResult<Vec<Option<f64>>> {
    validate_series("close", closes)?;
    let mut st = McGinleyState::new(eng.params)?;
    st.push_bars(closes)
}

pub fn mcginley_last(closes: &[f64], params: McGinleyParams) -> FinanceResult<Option<f64>> {
    validate_series("close", closes)?;
    let mut st = McGinleyState::new(params)?;
    for &c in closes {
        st.push(c)?;
    }
    Ok(st.last())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_is_first_close() {
        let s = mcginley(&[10.0, 12.0], McGinleyParams::new(10)).unwrap();
        assert_eq!(s[0], Some(10.0));
        assert!(s[1].unwrap() > 10.0);
    }

    #[test]
    fn constant_stays_flat() {
        let s = mcginley(&[7.0; 8], McGinleyParams::period_14()).unwrap();
        assert!(s.iter().all(|x| (*x.as_ref().unwrap() - 7.0).abs() < 1e-12));
    }

    #[test]
    fn stays_finite_when_price_crosses_zero() {
        let c = [
            -9.092706490341174,
            481.05979224038276,
            -94.09450489662709,
            79.32897157880802,
            -331.3734215023506,
            470.4932468538279,
            225.4620491952852,
            137.6838717887221,
            -136.71553070583863,
            455.2072308254852,
            -422.1976584466689,
            0.0,
            -331.4058297121995,
            80.82614954546985,
            1.5184741610125057,
            0.0,
            145.31357782401182,
            -416.9700071160548,
            -9.663663985321163,
            -410.29880266871544,
            -368.25846664088357,
            13.92155305334718,
            276.52252314036554,
            143.6428115019,
            398.3833709224124,
        ];
        let s = mcginley(&c, McGinleyParams::period_14()).unwrap();
        assert!(s.iter().all(|x| x.unwrap().is_finite()));
    }

    #[test]
    fn tracks_faster_than_sma_on_jump() {
        let mut c = vec![10.0; 20];
        c.push(20.0);
        let md = mcginley(&c, McGinleyParams::new(10))
            .unwrap()
            .last()
            .copied()
            .flatten()
            .unwrap();
        // After a jump the dynamic line should lift off 10.
        assert!(md > 10.0);
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..25).map(|i| 15.0 + (i as f64 * 0.2).sin()).collect();
        let p = McGinleyParams::period_14();
        let batch = mcginley(&c, p).unwrap();
        let mut st = McGinleyState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch, streamed);
    }
}
