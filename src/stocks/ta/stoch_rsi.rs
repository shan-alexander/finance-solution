//! # Stochastic RSI
//!
//! Stochastic oscillator applied to RSI (not to price):
//!
//! ```text
//! RSI     = Wilder RSI(close, rsi_period)
//! raw %K  = 100 * (RSI − LL(RSI, stoch_period)) / (HH − LL)
//! %K      = SMA(raw %K, k_smooth)
//! %D      = SMA(%K, d_period)
//! ```
//!
//! Default pack: RSI **14**, stoch **14**, `%K` smooth **3**, `%D` **3**.
//! Flat RSI window (HH == LL): carry previous raw `%K`, else **50** (same as price stochastic).
//!
//! ```
//! use finance_solution::stocks::ta::{stoch_rsi, StochRsiParams};
//! let c: Vec<f64> = (0..80).map(|i| 100.0 + (i as f64 * 0.3).sin() * 4.0).collect();
//! let s = stoch_rsi(&c, StochRsiParams::standard()).unwrap();
//! assert_eq!(s.k.len(), c.len());
//! assert!(s.last_kd().is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, push_sma_opt, validate_series};
use crate::stocks::ta::moving_average::SmaState;
use crate::stocks::ta::ring::{SlidingMax, SlidingMin};
use crate::stocks::ta::rsi::{RsiParams, RsiState};
use crate::util::error::FinanceResult;
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Stochastic RSI parameter pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StochRsiParams {
    pub rsi_period: usize,
    pub stoch_period: usize,
    pub k_smooth: usize,
    pub d_period: usize,
}

impl StochRsiParams {
    pub const fn new(
        rsi_period: usize,
        stoch_period: usize,
        k_smooth: usize,
        d_period: usize,
    ) -> Self {
        Self {
            rsi_period,
            stoch_period,
            k_smooth,
            d_period,
        }
    }

    /// Classic `(14, 14, 3, 3)`.
    pub const fn standard() -> Self {
        Self::new(14, 14, 3, 3)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedStochRsi {
    params: StochRsiParams,
}

impl ValidatedStochRsi {
    pub fn new(params: StochRsiParams) -> FinanceResult<Self> {
        PeriodLength::new(params.rsi_period)?;
        PeriodLength::new(params.stoch_period)?;
        PeriodLength::new(params.k_smooth)?;
        PeriodLength::new(params.d_period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> StochRsiParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<StochRsiSeries> {
        stoch_rsi_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StochRsiSeries {
    pub k: Vec<Option<f64>>,
    pub d: Vec<Option<f64>>,
    pub params: StochRsiParams,
}

impl StochRsiSeries {
    pub fn last_kd(&self) -> Option<(f64, f64)> {
        let k = self.k.iter().rev().find_map(|x| *x)?;
        let d = self.d.iter().rev().find_map(|x| *x)?;
        Some((k, d))
    }
}

/// One-bar Stochastic RSI output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StochRsiBar {
    pub k: Option<f64>,
    pub d: Option<f64>,
}

/// Incremental Stochastic RSI.
#[derive(Clone, Debug)]
pub struct StochRsiState {
    params: StochRsiParams,
    rsi: RsiState,
    hh: SlidingMax,
    ll: SlidingMin,
    k_sma: SmaState,
    d_sma: SmaState,
    prev_raw: Option<f64>,
    last: Option<StochRsiBar>,
}

impl StochRsiState {
    pub fn new(params: StochRsiParams) -> FinanceResult<Self> {
        let _ = ValidatedStochRsi::new(params)?;
        Ok(Self {
            params,
            rsi: RsiState::new(RsiParams::new(params.rsi_period))?,
            hh: SlidingMax::with_window(params.stoch_period),
            ll: SlidingMin::with_window(params.stoch_period),
            k_sma: SmaState::new(params.k_smooth)?,
            d_sma: SmaState::new(params.d_period)?,
            prev_raw: None,
            last: None,
        })
    }

    pub fn from_history(params: StochRsiParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> StochRsiParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.rsi.reset();
        self.hh.clear();
        self.ll.clear();
        self.k_sma.reset();
        self.d_sma.reset();
        self.prev_raw = None;
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<StochRsiBar> {
        let rsi = self.rsi.push(close)?;
        let bar = if let Some(r) = rsi {
            let hh = self.hh.push(r).unwrap();
            let ll = self.ll.push(r).unwrap();
            if self.hh.is_full() {
                let raw = if (hh - ll).abs() <= f64::EPSILON {
                    self.prev_raw.unwrap_or(50.0)
                } else {
                    100.0 * (r - ll) / (hh - ll)
                };
                self.prev_raw = Some(raw);
                let k = self.k_sma.push(raw)?;
                let d = push_sma_opt(&mut self.d_sma, k)?;
                StochRsiBar { k, d }
            } else {
                StochRsiBar { k: None, d: None }
            }
        } else {
            StochRsiBar { k: None, d: None }
        };
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<StochRsiBar>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<StochRsiBar> {
        self.last
    }
}

pub fn stoch_rsi(closes: &[f64], params: StochRsiParams) -> FinanceResult<StochRsiSeries> {
    ValidatedStochRsi::new(params)?.compute(closes)
}

fn stoch_rsi_validated(closes: &[f64], eng: ValidatedStochRsi) -> FinanceResult<StochRsiSeries> {
    let mut st = StochRsiState::new(eng.params)?;
    let bars = st.push_bars(closes)?;
    Ok(StochRsiSeries {
        k: bars.iter().map(|b| b.k).collect(),
        d: bars.iter().map(|b| b.d).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct StochRsiSolution {
    series: StochRsiSeries,
    closes: Vec<f64>,
    formula: String,
}

impl StochRsiSolution {
    pub fn series(&self) -> &StochRsiSeries {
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
            ("k", "f", true),
            ("d", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.k[i]),
                    opt_cell(self.series.d[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{stoch_rsi_solution, StochRsiParams};
/// let c: Vec<f64> = (0..80).map(|i| 100.0 + i as f64 * 0.2).collect();
/// let sol = stoch_rsi_solution(&c, StochRsiParams::standard()).unwrap();
/// assert!(sol.formula().contains("14"));
/// ```
pub fn stoch_rsi_solution(
    closes: &[f64],
    params: StochRsiParams,
) -> FinanceResult<StochRsiSolution> {
    let series = stoch_rsi(closes, params)?;
    Ok(StochRsiSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "StochRSI: RSI({}) then stoch({}, k={}, d={})",
            params.rsi_period, params.stoch_period, params.k_smooth, params.d_period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmup_then_defined() {
        let c: Vec<f64> = (0..80).map(|i| 100.0 + (i % 7) as f64).collect();
        let s = stoch_rsi(&c, StochRsiParams::standard()).unwrap();
        assert!(s.k.iter().take(20).all(|x| x.is_none()));
        assert!(s.last_kd().is_some());
        let (k, d) = s.last_kd().unwrap();
        assert!((0.0..=100.0).contains(&k));
        assert!((0.0..=100.0).contains(&d));
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..60)
            .map(|i| 50.0 + (i as f64 * 0.4).sin() * 3.0)
            .collect();
        let p = StochRsiParams::new(5, 5, 3, 3);
        let batch = stoch_rsi(&c, p).unwrap();
        let mut st = StochRsiState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.k[i], streamed[i].k);
            assert_eq!(batch.d[i], streamed[i].d);
        }
    }

    #[test]
    fn zero_period_err() {
        assert!(StochRsiState::new(StochRsiParams::new(0, 14, 3, 3)).is_err());
    }
}
