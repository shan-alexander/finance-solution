//! # Force Index
//!
//! Elder's Force Index: price change times volume, optionally EMA-smoothed.
//!
//! ```text
//! raw FI[i] = (close[i] − close[i−1]) × volume[i]     // None on bar 0
//! FI        = EMA(raw FI, period)                      // period 1 = raw
//! ```
//!
//! Default **period 13**. Warm-up: raw needs a prior close; EMA needs `period` raw samples.
//!
//! ```
//! use finance_solution::stocks::ta::{force_index, ForceIndexParams};
//! let c = [10.0, 11.0, 10.5];
//! let v = [100.0, 200.0, 50.0];
//! let s = force_index(&c, &v, ForceIndexParams::new(1)).unwrap();
//! assert!(s.force[0].is_none());
//! assert!((s.force[1].unwrap() - 200.0).abs() < 1e-12); // (11-10)*200
//! assert!((s.force[2].unwrap() + 25.0).abs() < 1e-12);  // (10.5-11)*50
//! ```

use crate::stocks::ta::common::{
    opt_cell, require_same_len, validate_positive_volume, validate_series,
};
use crate::stocks::ta::moving_average::EmaState;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ForceIndexParams {
    pub period: usize,
}

impl ForceIndexParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    /// Elder intermediate Force Index (EMA 13).
    pub const fn period_13() -> Self {
        Self { period: 13 }
    }

    /// Unsmoothed one-bar Force Index.
    pub const fn raw() -> Self {
        Self { period: 1 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedForceIndex {
    params: ForceIndexParams,
}

impl ValidatedForceIndex {
    pub fn new(params: ForceIndexParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> ForceIndexParams {
        self.params
    }

    pub fn compute(self, close: &[f64], volume: &[f64]) -> FinanceResult<ForceIndexSeries> {
        force_index_validated(close, volume, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForceIndexSeries {
    pub force: Vec<Option<f64>>,
    pub params: ForceIndexParams,
}

impl ForceIndexSeries {
    pub fn last(&self) -> Option<f64> {
        self.force.iter().rev().find_map(|x| *x)
    }
}

/// Incremental Force Index.
#[derive(Clone, Debug)]
pub struct ForceIndexState {
    params: ForceIndexParams,
    prev_close: Option<f64>,
    ema: Option<EmaState>,
    last: Option<f64>,
}

impl ForceIndexState {
    pub fn new(params: ForceIndexParams) -> FinanceResult<Self> {
        let _ = ValidatedForceIndex::new(params)?;
        let ema = if params.period > 1 {
            Some(EmaState::new(params.period)?)
        } else {
            None
        };
        Ok(Self {
            params,
            prev_close: None,
            ema,
            last: None,
        })
    }

    pub fn from_history(
        params: ForceIndexParams,
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(close, volume)?;
        Ok(s)
    }

    pub fn params(&self) -> ForceIndexParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev_close = None;
        if let Some(ema) = self.ema.as_mut() {
            ema.reset();
        }
        self.last = None;
    }

    pub fn push(&mut self, close: f64, volume: f64) -> FinanceResult<Option<f64>> {
        require_finite("close", close)?;
        require_finite("volume", volume)?;
        if volume < 0.0 {
            return Err(FinanceError::InvalidCashflow {
                message: "volume must be non-negative",
            });
        }
        let raw = match self.prev_close {
            None => {
                self.prev_close = Some(close);
                self.last = None;
                return Ok(None);
            }
            Some(pc) => (close - pc) * volume,
        };
        self.prev_close = Some(close);
        let val = if let Some(ema) = self.ema.as_mut() {
            ema.push(raw)?
        } else {
            Some(raw)
        };
        self.last = val;
        Ok(val)
    }

    pub fn push_bars(&mut self, close: &[f64], volume: &[f64]) -> FinanceResult<Vec<Option<f64>>> {
        validate_series("close", close)?;
        validate_positive_volume(volume)?;
        require_same_len(close, volume, "close/volume")?;
        let mut out = Vec::with_capacity(close.len());
        for i in 0..close.len() {
            out.push(self.push(close[i], volume[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        self.last
    }
}

pub fn force_index(
    close: &[f64],
    volume: &[f64],
    params: ForceIndexParams,
) -> FinanceResult<ForceIndexSeries> {
    ValidatedForceIndex::new(params)?.compute(close, volume)
}

fn force_index_validated(
    close: &[f64],
    volume: &[f64],
    eng: ValidatedForceIndex,
) -> FinanceResult<ForceIndexSeries> {
    let mut st = ForceIndexState::new(eng.params)?;
    let force = st.push_bars(close, volume)?;
    Ok(ForceIndexSeries {
        force,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct ForceIndexSolution {
    series: ForceIndexSeries,
    close: Vec<f64>,
    volume: Vec<f64>,
    formula: String,
}

impl ForceIndexSolution {
    pub fn series(&self) -> &ForceIndexSeries {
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
            ("volume", "f", true),
            ("force", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    self.volume[i].to_string(),
                    opt_cell(self.series.force[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{force_index_solution, ForceIndexParams};
/// let c = [10.0, 10.5, 10.25, 10.75];
/// let v = [100.0, 120.0, 80.0, 90.0];
/// let sol = force_index_solution(&c, &v, ForceIndexParams::raw()).unwrap();
/// assert!(sol.series().force[1].is_some());
/// ```
pub fn force_index_solution(
    close: &[f64],
    volume: &[f64],
    params: ForceIndexParams,
) -> FinanceResult<ForceIndexSolution> {
    let series = force_index(close, volume, params)?;
    Ok(ForceIndexSolution {
        series,
        close: close.to_vec(),
        volume: volume.to_vec(),
        formula: if params.period == 1 {
            "Force Index: (close − prior close) × volume".to_string()
        } else {
            format!(
                "Force Index: EMA({}, (close − prior close) × volume)",
                params.period
            )
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_word_problem() {
        let c = [10.0, 11.0, 10.5];
        let v = [100.0, 200.0, 50.0];
        let s = force_index(&c, &v, ForceIndexParams::raw()).unwrap();
        assert!(s.force[0].is_none());
        assert!((s.force[1].unwrap() - 200.0).abs() < 1e-12);
        assert!((s.force[2].unwrap() + 25.0).abs() < 1e-12);
    }

    #[test]
    fn ema_warmup() {
        let c: Vec<f64> = (1..=8).map(|x| 10.0 + x as f64).collect();
        let v = vec![10.0; 8];
        let s = force_index(&c, &v, ForceIndexParams::new(3)).unwrap();
        // raw starts at index 1; EMA-3 seeds on the 3rd raw sample → index 3
        assert!(s.force[2].is_none());
        assert!(s.force[3].is_some());
    }

    #[test]
    fn state_parity() {
        let c = [10.0, 10.4, 10.1, 10.8, 10.6, 11.0];
        let v = [100.0, 80.0, 90.0, 70.0, 60.0, 110.0];
        let p = ForceIndexParams::new(3);
        let batch = force_index(&c, &v, p).unwrap();
        let mut st = ForceIndexState::new(p).unwrap();
        let streamed = st.push_bars(&c, &v).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.force[i], streamed[i]);
        }
    }

    #[test]
    fn rejects_zero_period() {
        assert!(ForceIndexState::new(ForceIndexParams::new(0)).is_err());
    }
}
