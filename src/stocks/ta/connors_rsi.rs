//! # Connors RSI
//!
//! Composite of three 0–100 components:
//!
//! ```text
//! CRSI = ( RSI(close, rsi_period)
//!        + RSI(streak, streak_period)
//!        + PercentRank(ROC(1), rank_period) ) / 3
//! ```
//!
//! Default **3 / 2 / 100**. Streak is the signed count of consecutive up/down closes
//! (unchanged close → 0). PercentRank is TradingView-style: percent of the previous
//! `rank_period` ROC values that are `≤` the current ROC.
//!
//! ```
//! use finance_solution::stocks::ta::{connors_rsi, ConnorsRsiParams};
//! let c: Vec<f64> = (0..130).map(|i| 100.0 + (i as f64 * 0.2).sin() * 3.0).collect();
//! let s = connors_rsi(&c, ConnorsRsiParams::standard()).unwrap();
//! assert!(s.last().is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, validate_series};
use crate::stocks::ta::ring::RingF64;
use crate::stocks::ta::rsi::{RsiParams, RsiState};
use crate::util::error::{require_finite, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Connors RSI parameter pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConnorsRsiParams {
    pub rsi_period: usize,
    pub streak_period: usize,
    pub rank_period: usize,
}

impl ConnorsRsiParams {
    pub const fn new(rsi_period: usize, streak_period: usize, rank_period: usize) -> Self {
        Self {
            rsi_period,
            streak_period,
            rank_period,
        }
    }

    /// Classic `(3, 2, 100)`.
    pub const fn standard() -> Self {
        Self::new(3, 2, 100)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedConnorsRsi {
    params: ConnorsRsiParams,
}

impl ValidatedConnorsRsi {
    pub fn new(params: ConnorsRsiParams) -> FinanceResult<Self> {
        PeriodLength::new(params.rsi_period)?;
        PeriodLength::new(params.streak_period)?;
        PeriodLength::new(params.rank_period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> ConnorsRsiParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<ConnorsRsiSeries> {
        connors_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnorsRsiSeries {
    pub crsi: Vec<Option<f64>>,
    pub params: ConnorsRsiParams,
}

impl ConnorsRsiSeries {
    pub fn last(&self) -> Option<f64> {
        self.crsi.iter().rev().find_map(|x| *x)
    }
}

/// Incremental Connors RSI.
#[derive(Clone, Debug)]
pub struct ConnorsRsiState {
    params: ConnorsRsiParams,
    prev_close: Option<f64>,
    streak: f64,
    rsi_close: RsiState,
    rsi_streak: RsiState,
    roc_hist: RingF64,
    last: Option<f64>,
}

impl ConnorsRsiState {
    pub fn new(params: ConnorsRsiParams) -> FinanceResult<Self> {
        let _ = ValidatedConnorsRsi::new(params)?;
        Ok(Self {
            params,
            prev_close: None,
            streak: 0.0,
            rsi_close: RsiState::new(RsiParams::new(params.rsi_period))?,
            rsi_streak: RsiState::new(RsiParams::new(params.streak_period))?,
            roc_hist: RingF64::with_capacity(params.rank_period),
            last: None,
        })
    }

    pub fn from_history(params: ConnorsRsiParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> ConnorsRsiParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev_close = None;
        self.streak = 0.0;
        self.rsi_close.reset();
        self.rsi_streak.reset();
        self.roc_hist.clear();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        require_finite("close", close)?;
        let rsi_c = self.rsi_close.push(close)?;
        if let Some(prev) = self.prev_close {
            self.streak = next_streak(self.streak, close, prev);
        } else {
            self.streak = 0.0;
        }
        let rsi_s = self.rsi_streak.push(self.streak)?;
        let rank = if let Some(prev) = self.prev_close {
            if prev == 0.0 {
                None
            } else {
                let roc = 100.0 * (close - prev) / prev;
                let pr = if self.roc_hist.is_full() {
                    let mut count = 0.0;
                    for i in 0..self.roc_hist.len() {
                        if self.roc_hist.get_chronological(i) <= roc {
                            count += 1.0;
                        }
                    }
                    Some(100.0 * count / self.params.rank_period as f64)
                } else {
                    None
                };
                let _ = self.roc_hist.push(roc);
                pr
            }
        } else {
            None
        };
        self.prev_close = Some(close);
        let out = match (rsi_c, rsi_s, rank) {
            (Some(a), Some(b), Some(c)) => Some((a + b + c) / 3.0),
            _ => None,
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

fn next_streak(prev_streak: f64, close: f64, prev_close: f64) -> f64 {
    if close > prev_close {
        if prev_streak >= 0.0 {
            prev_streak + 1.0
        } else {
            1.0
        }
    } else if close < prev_close {
        if prev_streak <= 0.0 {
            prev_streak - 1.0
        } else {
            -1.0
        }
    } else {
        0.0
    }
}

pub fn connors_rsi(closes: &[f64], params: ConnorsRsiParams) -> FinanceResult<ConnorsRsiSeries> {
    ValidatedConnorsRsi::new(params)?.compute(closes)
}

fn connors_validated(closes: &[f64], eng: ValidatedConnorsRsi) -> FinanceResult<ConnorsRsiSeries> {
    let mut st = ConnorsRsiState::new(eng.params)?;
    let crsi = st.push_bars(closes)?;
    Ok(ConnorsRsiSeries {
        crsi,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct ConnorsRsiSolution {
    series: ConnorsRsiSeries,
    closes: Vec<f64>,
    formula: String,
}

impl ConnorsRsiSolution {
    pub fn series(&self) -> &ConnorsRsiSeries {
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
            ("crsi", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.crsi[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{connors_rsi_solution, ConnorsRsiParams};
/// let c: Vec<f64> = (0..40).map(|i| 100.0 + (i as f64 * 0.3).sin()).collect();
/// let sol = connors_rsi_solution(&c, ConnorsRsiParams::new(3, 2, 10)).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn connors_rsi_solution(
    closes: &[f64],
    params: ConnorsRsiParams,
) -> FinanceResult<ConnorsRsiSolution> {
    let series = connors_rsi(closes, params)?;
    Ok(ConnorsRsiSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "Connors RSI: (RSI(close,{}) + RSI(streak,{}) + PercentRank(ROC1,{})) / 3",
            params.rsi_period, params.streak_period, params.rank_period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmup_dominated_by_rank() {
        let c: Vec<f64> = (0..30).map(|i| 100.0 + (i % 5) as f64).collect();
        let s = connors_rsi(&c, ConnorsRsiParams::new(3, 2, 10)).unwrap();
        // ROC starts at index 1; need 10 prior ROC values → first rank at index 11
        assert!(s.crsi[10].is_none());
        assert!(s.crsi[11].is_some());
        let last = s.last().unwrap();
        assert!((0.0..=100.0).contains(&last));
    }

    #[test]
    fn streak_signs() {
        assert_eq!(next_streak(0.0, 11.0, 10.0), 1.0);
        assert_eq!(next_streak(1.0, 12.0, 11.0), 2.0);
        assert_eq!(next_streak(2.0, 11.0, 12.0), -1.0);
        assert_eq!(next_streak(-1.0, 10.0, 11.0), -2.0);
        assert_eq!(next_streak(-2.0, 10.0, 10.0), 0.0);
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..50)
            .map(|i| 40.0 + (i as f64 * 0.35).sin() * 2.0)
            .collect();
        let p = ConnorsRsiParams::new(3, 2, 8);
        let batch = connors_rsi(&c, p).unwrap();
        let mut st = ConnorsRsiState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch.crsi, streamed);
    }
}
