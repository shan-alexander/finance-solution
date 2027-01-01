//! # Awesome Oscillator and Accelerator/Decelerator
//!
//! Bill Williams:
//!
//! ```text
//! median = (high + low) / 2
//! AO     = SMA(median, 5) − SMA(median, 34)
//! AC     = AO − SMA(AO, 5)
//! ```
//!
//! Defaults **5 / 34**, AC smooth **5**. This is the TradingView / TWS form
//! (`AC = AO − SMA(AO, 5)`), not the extra outer SMA some platforms apply.
//!
//! ```
//! use finance_solution::stocks::ta::{accelerator, AcceleratorParams};
//! let h: Vec<f64> = (1..=50).map(|x| 10.0 + x as f64).collect();
//! let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
//! let s = accelerator(&h, &l, AcceleratorParams::standard()).unwrap();
//! assert!(s.ao[32].is_none());
//! assert!(s.ao[33].is_some());
//! assert!(s.ac[36].is_none());
//! assert!(s.ac[37].is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, push_sma_opt, require_same_len, validate_series};
use crate::stocks::ta::moving_average::SmaState;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// AO / AC lookbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AcceleratorParams {
    pub fast: usize,
    pub slow: usize,
    pub ac_smooth: usize,
}

impl AcceleratorParams {
    pub const fn new(fast: usize, slow: usize, ac_smooth: usize) -> Self {
        Self {
            fast,
            slow,
            ac_smooth,
        }
    }

    /// Classic Bill Williams `(5, 34)` with AC SMA 5.
    pub const fn standard() -> Self {
        Self::new(5, 34, 5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedAccelerator {
    params: AcceleratorParams,
}

impl ValidatedAccelerator {
    pub fn new(params: AcceleratorParams) -> FinanceResult<Self> {
        PeriodLength::new(params.fast)?;
        PeriodLength::new(params.slow)?;
        PeriodLength::new(params.ac_smooth)?;
        if params.fast >= params.slow {
            return Err(FinanceError::Unsolvable {
                message: "Accelerator fast period must be < slow period",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> AcceleratorParams {
        self.params
    }

    pub fn compute(self, high: &[f64], low: &[f64]) -> FinanceResult<AcceleratorSeries> {
        accelerator_validated(high, low, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AcceleratorSeries {
    pub ao: Vec<Option<f64>>,
    pub ac: Vec<Option<f64>>,
    pub params: AcceleratorParams,
}

impl AcceleratorSeries {
    pub fn last(&self) -> Option<(f64, f64)> {
        let n = self.ac.len();
        if n == 0 {
            return None;
        }
        Some((self.ao[n - 1]?, self.ac[n - 1]?))
    }
}

/// One-bar AO / AC output once AC is defined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcceleratorBar {
    pub ao: f64,
    pub ac: f64,
}

/// Incremental Awesome / Accelerator oscillator.
#[derive(Clone, Debug)]
pub struct AcceleratorState {
    params: AcceleratorParams,
    fast: SmaState,
    slow: SmaState,
    ac_sma: SmaState,
    last_ao: Option<f64>,
    last: Option<AcceleratorBar>,
}

impl AcceleratorState {
    pub fn new(params: AcceleratorParams) -> FinanceResult<Self> {
        let _ = ValidatedAccelerator::new(params)?;
        Ok(Self {
            params,
            fast: SmaState::new(params.fast)?,
            slow: SmaState::new(params.slow)?,
            ac_sma: SmaState::new(params.ac_smooth)?,
            last_ao: None,
            last: None,
        })
    }

    pub fn from_history(
        params: AcceleratorParams,
        high: &[f64],
        low: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low)?;
        Ok(s)
    }

    pub fn params(&self) -> AcceleratorParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.fast.reset();
        self.slow.reset();
        self.ac_sma.reset();
        self.last_ao = None;
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64) -> FinanceResult<Option<AcceleratorBar>> {
        require_finite("high", high)?;
        require_finite("low", low)?;
        if high < low {
            return Err(FinanceError::InvalidCashflow {
                message: "high must be >= low for each bar",
            });
        }
        let median = 0.5 * (high + low);
        let fast = self.fast.push(median)?;
        let slow = self.slow.push(median)?;
        let ao = match (fast, slow) {
            (Some(f), Some(s)) => Some(f - s),
            _ => None,
        };
        self.last_ao = ao;
        let ac_avg = push_sma_opt(&mut self.ac_sma, ao)?;
        match (ao, ac_avg) {
            (Some(ao), Some(avg)) => {
                let bar = AcceleratorBar { ao, ac: ao - avg };
                self.last = Some(bar);
                Ok(Some(bar))
            }
            _ => {
                self.last = None;
                Ok(None)
            }
        }
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
    ) -> FinanceResult<Vec<Option<AcceleratorBar>>> {
        validate_series("high", high)?;
        validate_series("low", low)?;
        require_same_len(high, low, "high/low")?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<AcceleratorBar> {
        self.last
    }

    pub fn last_ao(&self) -> Option<f64> {
        self.last_ao
    }
}

pub fn accelerator(
    high: &[f64],
    low: &[f64],
    params: AcceleratorParams,
) -> FinanceResult<AcceleratorSeries> {
    ValidatedAccelerator::new(params)?.compute(high, low)
}

/// Awesome Oscillator only: `SMA(median, fast) − SMA(median, slow)`.
pub fn awesome_oscillator(
    high: &[f64],
    low: &[f64],
    params: AcceleratorParams,
) -> FinanceResult<Vec<Option<f64>>> {
    Ok(accelerator(high, low, params)?.ao)
}

fn accelerator_validated(
    high: &[f64],
    low: &[f64],
    eng: ValidatedAccelerator,
) -> FinanceResult<AcceleratorSeries> {
    let mut st = AcceleratorState::new(eng.params)?;
    validate_series("high", high)?;
    validate_series("low", low)?;
    require_same_len(high, low, "high/low")?;
    let mut ao = Vec::with_capacity(high.len());
    let mut ac = Vec::with_capacity(high.len());
    for i in 0..high.len() {
        let _ = st.push(high[i], low[i])?;
        ao.push(st.last_ao());
        ac.push(st.last().map(|b| b.ac));
    }
    Ok(AcceleratorSeries {
        ao,
        ac,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct AcceleratorSolution {
    series: AcceleratorSeries,
    high: Vec<f64>,
    low: Vec<f64>,
    formula: String,
}

impl AcceleratorSolution {
    pub fn series(&self) -> &AcceleratorSeries {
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
            ("ao", "f", true),
            ("ac", "f", true),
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
                    opt_cell(self.series.ao[i]),
                    opt_cell(self.series.ac[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{accelerator_solution, AcceleratorParams};
/// let h: Vec<f64> = (1..=50).map(|x| 10.0 + x as f64).collect();
/// let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
/// let sol = accelerator_solution(&h, &l, AcceleratorParams::standard()).unwrap();
/// assert!(sol.series().ac[37].is_some());
/// ```
pub fn accelerator_solution(
    high: &[f64],
    low: &[f64],
    params: AcceleratorParams,
) -> FinanceResult<AcceleratorSolution> {
    let series = accelerator(high, low, params)?;
    Ok(AcceleratorSolution {
        series,
        high: high.to_vec(),
        low: low.to_vec(),
        formula: format!(
            "AO = SMA(median,{}) − SMA(median,{}); AC = AO − SMA(AO,{})",
            params.fast, params.slow, params.ac_smooth
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmup_indices() {
        let h: Vec<f64> = (1..=50).map(|x| 10.0 + x as f64).collect();
        let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
        let s = accelerator(&h, &l, AcceleratorParams::standard()).unwrap();
        assert!(s.ao[32].is_none());
        assert!(s.ao[33].is_some());
        assert!(s.ac[36].is_none());
        assert!(s.ac[37].is_some());
    }

    #[test]
    fn rising_median_positive_ao() {
        let h: Vec<f64> = (1..=50).map(|x| 10.0 + x as f64).collect();
        let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
        let s = accelerator(&h, &l, AcceleratorParams::standard()).unwrap();
        assert!(s.ao[49].unwrap() > 0.0);
    }

    #[test]
    fn fast_not_lt_slow_err() {
        assert!(AcceleratorState::new(AcceleratorParams::new(34, 5, 5)).is_err());
    }

    #[test]
    fn state_parity() {
        let h: Vec<f64> = (0..45).map(|i| 20.0 + (i as f64 * 0.3).sin()).collect();
        let l: Vec<f64> = h.iter().map(|x| x - 0.8).collect();
        let p = AcceleratorParams::new(3, 8, 3);
        let batch = accelerator(&h, &l, p).unwrap();
        let mut st = AcceleratorState::new(p).unwrap();
        for i in 0..h.len() {
            let _ = st.push(h[i], l[i]).unwrap();
            assert_eq!(batch.ao[i], st.last_ao());
            assert_eq!(batch.ac[i], st.last().map(|b| b.ac));
        }
    }
}
