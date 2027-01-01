//! # 52-week High/Low
//!
//! Rolling highest high and lowest low. Default **252** bars — the usual US
//! equity trading-year stand-in for 52 weeks. Pass a different `period` when
//! your bars are not daily; this crate does not own a calendar.
//!
//! ```
//! use finance_solution::stocks::ta::{high_low_52, HighLow52Params};
//! let h = [10.0, 12.0, 11.0, 13.0];
//! let l = [9.0, 10.0, 9.5, 11.0];
//! let s = high_low_52(&h, &l, HighLow52Params::new(3)).unwrap();
//! assert!(s.high[1].is_none());
//! assert!((s.high[2].unwrap() - 12.0).abs() < 1e-12);
//! assert!((s.low[2].unwrap() - 9.0).abs() < 1e-12);
//! ```

use crate::stocks::ta::common::{opt_cell, require_same_len, validate_series};
use crate::stocks::ta::ring::{SlidingMax, SlidingMin};
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// 52-week high/low lookback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HighLow52Params {
    pub period: usize,
}

impl HighLow52Params {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    /// 252 daily bars ≈ 52 weeks.
    pub const fn period_252() -> Self {
        Self { period: 252 }
    }
}

impl Default for HighLow52Params {
    fn default() -> Self {
        Self::period_252()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedHighLow52 {
    params: HighLow52Params,
}

impl ValidatedHighLow52 {
    pub fn new(params: HighLow52Params) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> HighLow52Params {
        self.params
    }

    pub fn compute(self, high: &[f64], low: &[f64]) -> FinanceResult<HighLow52Series> {
        high_low_52_validated(high, low, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HighLow52Series {
    pub high: Vec<Option<f64>>,
    pub low: Vec<Option<f64>>,
    pub params: HighLow52Params,
}

impl HighLow52Series {
    pub fn last(&self) -> Option<(f64, f64)> {
        let n = self.high.len();
        if n == 0 {
            return None;
        }
        Some((self.high[n - 1]?, self.low[n - 1]?))
    }
}

/// One-bar 52-week high/low.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HighLow52Bar {
    pub high: f64,
    pub low: f64,
}

/// Incremental 52-week high/low. After warm-up each [`push`](Self::push) is amortized O(1).
#[derive(Clone, Debug)]
pub struct HighLow52State {
    params: HighLow52Params,
    high_max: SlidingMax,
    low_min: SlidingMin,
    last: Option<HighLow52Bar>,
}

impl HighLow52State {
    pub fn new(params: HighLow52Params) -> FinanceResult<Self> {
        let _ = ValidatedHighLow52::new(params)?;
        Ok(Self {
            params,
            high_max: SlidingMax::with_window(params.period),
            low_min: SlidingMin::with_window(params.period),
            last: None,
        })
    }

    pub fn from_history(params: HighLow52Params, high: &[f64], low: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low)?;
        Ok(s)
    }

    pub fn params(&self) -> HighLow52Params {
        self.params
    }

    pub fn reset(&mut self) {
        self.high_max.clear();
        self.low_min.clear();
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64) -> FinanceResult<Option<HighLow52Bar>> {
        require_finite("high", high)?;
        require_finite("low", low)?;
        if high < low {
            return Err(FinanceError::InvalidCashflow {
                message: "high must be >= low for each bar",
            });
        }
        let (Some(u), Some(l)) = (self.high_max.push(high), self.low_min.push(low)) else {
            self.last = None;
            return Ok(None);
        };
        if !self.high_max.is_full() {
            self.last = None;
            return Ok(None);
        }
        let bar = HighLow52Bar { high: u, low: l };
        self.last = Some(bar);
        Ok(Some(bar))
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
    ) -> FinanceResult<Vec<Option<HighLow52Bar>>> {
        validate_series("high", high)?;
        validate_series("low", low)?;
        require_same_len(high, low, "high/low")?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<HighLow52Bar> {
        self.last
    }
}

pub fn high_low_52(
    high: &[f64],
    low: &[f64],
    params: HighLow52Params,
) -> FinanceResult<HighLow52Series> {
    ValidatedHighLow52::new(params)?.compute(high, low)
}

fn high_low_52_validated(
    high: &[f64],
    low: &[f64],
    eng: ValidatedHighLow52,
) -> FinanceResult<HighLow52Series> {
    let mut st = HighLow52State::new(eng.params)?;
    let bars = st.push_bars(high, low)?;
    Ok(HighLow52Series {
        high: bars.iter().map(|b| b.map(|x| x.high)).collect(),
        low: bars.iter().map(|b| b.map(|x| x.low)).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct HighLow52Solution {
    series: HighLow52Series,
    high: Vec<f64>,
    low: Vec<f64>,
    formula: String,
}

impl HighLow52Solution {
    pub fn series(&self) -> &HighLow52Series {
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
            ("high", "f", true),
            ("low", "f", true),
            ("hh", "f", true),
            ("ll", "f", true),
        ]);
        let data = self
            .high
            .iter()
            .enumerate()
            .map(|(i, h)| {
                vec![
                    i.to_string(),
                    h.to_string(),
                    self.low[i].to_string(),
                    opt_cell(self.series.high[i]),
                    opt_cell(self.series.low[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{high_low_52_solution, HighLow52Params};
/// let h = [10.0, 11.0, 12.0];
/// let l = [9.0, 9.5, 10.0];
/// let sol = high_low_52_solution(&h, &l, HighLow52Params::new(2)).unwrap();
/// assert!(sol.series().high[1].is_some());
/// ```
pub fn high_low_52_solution(
    high: &[f64],
    low: &[f64],
    params: HighLow52Params,
) -> FinanceResult<HighLow52Solution> {
    let series = high_low_52(high, low, params)?;
    Ok(HighLow52Solution {
        series,
        high: high.to_vec(),
        low: low.to_vec(),
        formula: format!(
            "52-week High/Low: rolling max(high, {}) / min(low, {})",
            params.period, params.period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmup_and_window() {
        let h = [10.0, 12.0, 11.0, 13.0];
        let l = [9.0, 10.0, 9.5, 11.0];
        let s = high_low_52(&h, &l, HighLow52Params::new(3)).unwrap();
        assert!(s.high[1].is_none());
        assert!((s.high[2].unwrap() - 12.0).abs() < 1e-12);
        assert!((s.low[2].unwrap() - 9.0).abs() < 1e-12);
        assert!((s.high[3].unwrap() - 13.0).abs() < 1e-12);
        assert!((s.low[3].unwrap() - 9.5).abs() < 1e-12);
    }

    #[test]
    fn default_period_is_252() {
        assert_eq!(HighLow52Params::default().period, 252);
    }

    #[test]
    fn state_parity() {
        let h = [10.0, 10.5, 10.2, 10.8, 11.0];
        let l = [9.5, 10.0, 9.8, 10.1, 10.4];
        let p = HighLow52Params::new(3);
        let batch = high_low_52(&h, &l, p).unwrap();
        let mut st = HighLow52State::new(p).unwrap();
        let streamed = st.push_bars(&h, &l).unwrap();
        for i in 0..h.len() {
            assert_eq!(batch.high[i], streamed[i].map(|b| b.high));
            assert_eq!(batch.low[i], streamed[i].map(|b| b.low));
        }
    }
}
