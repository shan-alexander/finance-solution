//! # Chande Momentum Oscillator (CMO)
//!
//! ```text
//! Su  = sum of up-closes over `period`
//! Sd  = sum of down-closes over `period`
//! CMO = 100 * (Su − Sd) / (Su + Sd)
//! ```
//!
//! Default **period 14**. First CMO at index `period` (needs `period` changes).
//! Flat window (`Su + Sd == 0`) → **0**.
//!
//! ```
//! use finance_solution::stocks::ta::{cmo, CmoParams};
//! let c: Vec<f64> = (0..30).map(|i| 100.0 + i as f64).collect();
//! let s = cmo(&c, CmoParams::period_14()).unwrap();
//! assert!(s.cmo[13].is_none());
//! assert!((s.cmo[14].unwrap() - 100.0).abs() < 1e-12);
//! ```

use crate::stocks::ta::common::{opt_cell, validate_series};
use crate::stocks::ta::ring::RingF64;
use crate::util::error::{require_finite, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// CMO lookback pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CmoParams {
    pub period: usize,
}

impl CmoParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    pub const fn period_14() -> Self {
        Self { period: 14 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedCmo {
    params: CmoParams,
}

impl ValidatedCmo {
    pub fn new(params: CmoParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> CmoParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<CmoSeries> {
        cmo_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CmoSeries {
    pub cmo: Vec<Option<f64>>,
    pub params: CmoParams,
}

impl CmoSeries {
    pub fn last(&self) -> Option<f64> {
        self.cmo.iter().rev().find_map(|x| *x)
    }
}

/// Incremental CMO.
#[derive(Clone, Debug)]
pub struct CmoState {
    params: CmoParams,
    prev_close: Option<f64>,
    changes: RingF64,
    last: Option<f64>,
}

impl CmoState {
    pub fn new(params: CmoParams) -> FinanceResult<Self> {
        let _ = ValidatedCmo::new(params)?;
        Ok(Self {
            params,
            prev_close: None,
            changes: RingF64::with_capacity(params.period),
            last: None,
        })
    }

    pub fn from_history(params: CmoParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> CmoParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev_close = None;
        self.changes.clear();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        require_finite("close", close)?;
        let out = if let Some(prev) = self.prev_close {
            let _ = self.changes.push(close - prev);
            if self.changes.is_full() {
                let mut su = 0.0;
                let mut sd = 0.0;
                for i in 0..self.changes.len() {
                    let ch = self.changes.get_chronological(i);
                    if ch > 0.0 {
                        su += ch;
                    } else {
                        sd -= ch;
                    }
                }
                let denom = su + sd;
                let v = if denom == 0.0 {
                    0.0
                } else {
                    100.0 * (su - sd) / denom
                };
                self.last = Some(v);
                Some(v)
            } else {
                self.last = None;
                None
            }
        } else {
            None
        };
        self.prev_close = Some(close);
        Ok(out)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<Option<f64>>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        self.last
    }
}

pub fn cmo(closes: &[f64], params: CmoParams) -> FinanceResult<CmoSeries> {
    ValidatedCmo::new(params)?.compute(closes)
}

fn cmo_validated(closes: &[f64], eng: ValidatedCmo) -> FinanceResult<CmoSeries> {
    let mut st = CmoState::new(eng.params)?;
    let cmo = st.push_bars(closes)?;
    Ok(CmoSeries {
        cmo,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct CmoSolution {
    series: CmoSeries,
    closes: Vec<f64>,
    formula: String,
}

impl CmoSolution {
    pub fn series(&self) -> &CmoSeries {
        &self.series
    }
    pub fn formula(&self) -> &str {
        &self.formula
    }
    pub fn print_table(&self) {
        self.print_table_locale_opt(None, None);
    }
    pub fn print_table_locale(&self, locale: &num_format::Locale, precision: usize) {
        self.print_table_locale_opt(Some(locale), Some(precision));
    }
    fn print_table_locale_opt(
        &self,
        locale: Option<&num_format::Locale>,
        precision: Option<usize>,
    ) {
        let columns = columns_with_strings(&[
            ("period", "i", true),
            ("close", "f", true),
            ("cmo", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.cmo[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{cmo_solution, CmoParams};
/// let c: Vec<f64> = (0..30).map(|i| 50.0 + i as f64).collect();
/// let sol = cmo_solution(&c, CmoParams::period_14()).unwrap();
/// assert!(sol.series().last().unwrap() > 0.0);
/// ```
pub fn cmo_solution(closes: &[f64], params: CmoParams) -> FinanceResult<CmoSolution> {
    let series = cmo(closes, params)?;
    Ok(CmoSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "CMO({}): 100 * (sum_up − sum_down) / (sum_up + sum_down)",
            params.period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rising_is_plus_100() {
        let c: Vec<f64> = (0..20).map(|i| 10.0 + i as f64).collect();
        let s = cmo(&c, CmoParams::new(5)).unwrap();
        assert!(s.cmo[4].is_none());
        assert!((s.cmo[5].unwrap() - 100.0).abs() < 1e-12);
    }

    #[test]
    fn falling_is_minus_100() {
        let c: Vec<f64> = (0..20).map(|i| 40.0 - i as f64).collect();
        let last = cmo(&c, CmoParams::new(5)).unwrap().last().unwrap();
        assert!((last + 100.0).abs() < 1e-12);
    }

    #[test]
    fn flat_is_zero() {
        let c = vec![10.0; 20];
        let last = cmo(&c, CmoParams::new(5)).unwrap().last().unwrap();
        assert!(last.abs() < 1e-12);
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..40)
            .map(|i| 20.0 + (i as f64 * 0.5).sin() * 2.0)
            .collect();
        let p = CmoParams::new(9);
        let batch = cmo(&c, p).unwrap();
        let mut st = CmoState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch.cmo, streamed);
    }
}
