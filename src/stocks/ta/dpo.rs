//! # Detrended Price Oscillator (DPO)
//!
//! Causal (TradingView-style) DPO — usable live:
//!
//! ```text
//! shift = period / 2 + 1
//! DPO   = close − SMA(period) shifted back `shift` bars
//! ```
//!
//! Default **period 20** (`shift = 11`). This is **not** the look-ahead plot that
//! places `close[t − shift] − SMA[t]` on the past bar.
//!
//! ```
//! use finance_solution::stocks::ta::{dpo, DpoParams};
//! let c: Vec<f64> = (1..=40).map(|x| 100.0 + x as f64).collect();
//! let s = dpo(&c, DpoParams::period_20()).unwrap();
//! assert!(s.dpo[29].is_none());
//! assert!(s.dpo[30].is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, validate_series};
use crate::stocks::ta::moving_average::SmaState;
use crate::stocks::ta::ring::RingF64;
use crate::util::error::{require_finite, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// DPO lookback pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DpoParams {
    pub period: usize,
}

impl DpoParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    pub const fn period_20() -> Self {
        Self { period: 20 }
    }

    /// Bars the SMA is shifted back: `period / 2 + 1`.
    pub const fn shift(self) -> usize {
        self.period / 2 + 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedDpo {
    params: DpoParams,
}

impl ValidatedDpo {
    pub fn new(params: DpoParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> DpoParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<DpoSeries> {
        dpo_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DpoSeries {
    pub dpo: Vec<Option<f64>>,
    pub params: DpoParams,
}

impl DpoSeries {
    pub fn last(&self) -> Option<f64> {
        self.dpo.iter().rev().find_map(|x| *x)
    }
}

/// Incremental DPO.
#[derive(Clone, Debug)]
pub struct DpoState {
    params: DpoParams,
    sma: SmaState,
    sma_lag: RingF64,
    last: Option<f64>,
}

impl DpoState {
    pub fn new(params: DpoParams) -> FinanceResult<Self> {
        let _ = ValidatedDpo::new(params)?;
        Ok(Self {
            params,
            sma: SmaState::new(params.period)?,
            sma_lag: RingF64::with_capacity(params.shift()),
            last: None,
        })
    }

    pub fn from_history(params: DpoParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> DpoParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.sma.reset();
        self.sma_lag.clear();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        require_finite("close", close)?;
        let sma = self.sma.push(close)?;
        let out = if let Some(s) = sma {
            let v = if self.sma_lag.is_full() {
                Some(close - self.sma_lag.oldest().unwrap())
            } else {
                None
            };
            let _ = self.sma_lag.push(s);
            v
        } else {
            None
        };
        self.last = out;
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

pub fn dpo(closes: &[f64], params: DpoParams) -> FinanceResult<DpoSeries> {
    ValidatedDpo::new(params)?.compute(closes)
}

fn dpo_validated(closes: &[f64], eng: ValidatedDpo) -> FinanceResult<DpoSeries> {
    let mut st = DpoState::new(eng.params)?;
    let dpo = st.push_bars(closes)?;
    Ok(DpoSeries {
        dpo,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct DpoSolution {
    series: DpoSeries,
    closes: Vec<f64>,
    formula: String,
}

impl DpoSolution {
    pub fn series(&self) -> &DpoSeries {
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
            ("dpo", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.dpo[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{dpo_solution, DpoParams};
/// let c: Vec<f64> = (1..=40).map(|x| 50.0 + x as f64 * 0.2).collect();
/// let sol = dpo_solution(&c, DpoParams::period_20()).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn dpo_solution(closes: &[f64], params: DpoParams) -> FinanceResult<DpoSolution> {
    let series = dpo(closes, params)?;
    Ok(DpoSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "DPO({}): close − SMA({}) shifted back {} bars",
            params.period,
            params.period,
            params.shift()
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::ta::sma;

    #[test]
    fn matches_manual_shift() {
        let c: Vec<f64> = (1..=40).map(|x| 100.0 + x as f64 * 0.3).collect();
        let p = DpoParams::new(6);
        let s = dpo(&c, p).unwrap();
        let m = sma(&c, 6).unwrap();
        let shift = p.shift();
        // SMA first at index 5; first DPO at 5+shift
        let first = 5 + shift;
        assert!(s.dpo[first - 1].is_none());
        let i = first;
        let exp = c[i] - m[i - shift].unwrap();
        assert!((s.dpo[i].unwrap() - exp).abs() < 1e-12);
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..40)
            .map(|i| 30.0 + (i as f64 * 0.4).sin() * 2.0)
            .collect();
        let p = DpoParams::new(8);
        let batch = dpo(&c, p).unwrap();
        let mut st = DpoState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch.dpo, streamed);
    }
}
