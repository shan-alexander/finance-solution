//! # Rolling Correlation Coefficient
//!
//! Pearson correlation of two equal-length series over a moving window:
//!
//! ```text
//! ρ = Σ(dx·dy) / sqrt(Σdx² · Σdy²)
//! ```
//!
//! Default **period 20**. Needs `period ≥ 2`. If either window has zero variance,
//! the bar is `None`. Pass log prices if you want correlation of log moves.
//!
//! ```
//! use finance_solution::stocks::ta::{rolling_correlation, RollingCorrParams};
//! let x = [1.0, 2.0, 3.0, 4.0, 5.0];
//! let y = [2.0, 4.0, 6.0, 8.0, 10.0];
//! let s = rolling_correlation(&x, &y, RollingCorrParams::new(3)).unwrap();
//! assert!(s.corr[1].is_none());
//! assert!((s.corr[2].unwrap() - 1.0).abs() < 1e-12);
//! ```

use crate::stocks::ta::common::{opt_cell, require_same_len, validate_series};
use crate::stocks::ta::ring::RingF64;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Rolling correlation lookback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RollingCorrParams {
    pub period: usize,
}

impl RollingCorrParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    pub const fn period_20() -> Self {
        Self { period: 20 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedRollingCorr {
    params: RollingCorrParams,
}

impl ValidatedRollingCorr {
    pub fn new(params: RollingCorrParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        if params.period < 2 {
            return Err(FinanceError::Unsolvable {
                message: "rolling correlation requires period >= 2",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> RollingCorrParams {
        self.params
    }

    pub fn compute(self, x: &[f64], y: &[f64]) -> FinanceResult<RollingCorrSeries> {
        rolling_corr_validated(x, y, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RollingCorrSeries {
    pub corr: Vec<Option<f64>>,
    pub params: RollingCorrParams,
}

impl RollingCorrSeries {
    pub fn last(&self) -> Option<f64> {
        self.corr.iter().rev().find_map(|x| *x)
    }
}

/// Incremental rolling Pearson correlation.
#[derive(Clone, Debug)]
pub struct RollingCorrState {
    params: RollingCorrParams,
    x: RingF64,
    y: RingF64,
    scratch_x: Vec<f64>,
    scratch_y: Vec<f64>,
    last: Option<f64>,
}

impl RollingCorrState {
    pub fn new(params: RollingCorrParams) -> FinanceResult<Self> {
        let _ = ValidatedRollingCorr::new(params)?;
        Ok(Self {
            params,
            x: RingF64::with_capacity(params.period),
            y: RingF64::with_capacity(params.period),
            scratch_x: Vec::with_capacity(params.period),
            scratch_y: Vec::with_capacity(params.period),
            last: None,
        })
    }

    pub fn from_history(params: RollingCorrParams, x: &[f64], y: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(x, y)?;
        Ok(s)
    }

    pub fn params(&self) -> RollingCorrParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.x.clear();
        self.y.clear();
        self.last = None;
    }

    pub fn push(&mut self, x: f64, y: f64) -> FinanceResult<Option<f64>> {
        require_finite("x", x)?;
        require_finite("y", y)?;
        let _ = self.x.push(x);
        let _ = self.y.push(y);
        if !self.x.is_full() {
            self.last = None;
            return Ok(None);
        }
        self.x.copy_ordered(&mut self.scratch_x);
        self.y.copy_ordered(&mut self.scratch_y);
        let val = pearson_window(&self.scratch_x, &self.scratch_y);
        self.last = val;
        Ok(val)
    }

    pub fn push_bars(&mut self, x: &[f64], y: &[f64]) -> FinanceResult<Vec<Option<f64>>> {
        validate_series("x", x)?;
        validate_series("y", y)?;
        require_same_len(x, y, "x/y")?;
        let mut out = Vec::with_capacity(x.len());
        for i in 0..x.len() {
            out.push(self.push(x[i], y[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        self.last
    }
}

fn pearson_window(x: &[f64], y: &[f64]) -> Option<f64> {
    let n = x.len() as f64;
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    let mut sxy = 0.0;
    for i in 0..x.len() {
        sx += x[i];
        sy += y[i];
        sxx += x[i] * x[i];
        syy += y[i] * y[i];
        sxy += x[i] * y[i];
    }
    let num = n * sxy - sx * sy;
    let dx = n * sxx - sx * sx;
    let dy = n * syy - sy * sy;
    if dx <= 0.0 || dy <= 0.0 {
        return None;
    }
    Some(num / (dx.sqrt() * dy.sqrt()))
}

pub fn rolling_correlation(
    x: &[f64],
    y: &[f64],
    params: RollingCorrParams,
) -> FinanceResult<RollingCorrSeries> {
    ValidatedRollingCorr::new(params)?.compute(x, y)
}

fn rolling_corr_validated(
    x: &[f64],
    y: &[f64],
    eng: ValidatedRollingCorr,
) -> FinanceResult<RollingCorrSeries> {
    let mut st = RollingCorrState::new(eng.params)?;
    let corr = st.push_bars(x, y)?;
    Ok(RollingCorrSeries {
        corr,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct RollingCorrSolution {
    series: RollingCorrSeries,
    x: Vec<f64>,
    y: Vec<f64>,
    formula: String,
}

impl RollingCorrSolution {
    pub fn series(&self) -> &RollingCorrSeries {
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
            ("x", "f", true),
            ("y", "f", true),
            ("corr", "f", true),
        ]);
        let data = self
            .x
            .iter()
            .enumerate()
            .map(|(i, xv)| {
                vec![
                    i.to_string(),
                    xv.to_string(),
                    self.y[i].to_string(),
                    opt_cell(self.series.corr[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{rolling_correlation_solution, RollingCorrParams};
/// let x = [1.0, 2.0, 3.0, 4.0];
/// let y = [1.0, 2.0, 3.0, 4.0];
/// let sol = rolling_correlation_solution(&x, &y, RollingCorrParams::new(3)).unwrap();
/// assert!(sol.series().corr[2].is_some());
/// ```
pub fn rolling_correlation_solution(
    x: &[f64],
    y: &[f64],
    params: RollingCorrParams,
) -> FinanceResult<RollingCorrSolution> {
    let series = rolling_correlation(x, y, params)?;
    Ok(RollingCorrSolution {
        series,
        x: x.to_vec(),
        y: y.to_vec(),
        formula: format!("Rolling Pearson correlation, period {}", params.period),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::risk::correlation;

    #[test]
    fn matches_full_sample_on_last_window() {
        let x = [1.0, 2.0, 3.0, 4.0, 6.0];
        let y = [2.0, 1.0, 4.0, 3.0, 5.0];
        let s = rolling_correlation(&x, &y, RollingCorrParams::new(5)).unwrap();
        let full = correlation(&x, &y).unwrap();
        assert!((s.corr[4].unwrap() - full).abs() < 1e-12);
    }

    #[test]
    fn zero_variance_is_none() {
        let x = [1.0, 1.0, 1.0];
        let y = [2.0, 3.0, 4.0];
        let s = rolling_correlation(&x, &y, RollingCorrParams::new(3)).unwrap();
        assert!(s.corr[2].is_none());
    }

    #[test]
    fn period_one_err() {
        assert!(RollingCorrState::new(RollingCorrParams::new(1)).is_err());
    }

    #[test]
    fn state_parity() {
        let x = [1.0, 2.0, 2.5, 3.0, 2.8, 3.4];
        let y = [1.1, 1.9, 2.6, 2.7, 3.0, 3.2];
        let p = RollingCorrParams::new(4);
        let batch = rolling_correlation(&x, &y, p).unwrap();
        let mut st = RollingCorrState::new(p).unwrap();
        let streamed = st.push_bars(&x, &y).unwrap();
        for i in 0..x.len() {
            match (batch.corr[i], streamed[i]) {
                (None, None) => {}
                (Some(a), Some(b)) => assert!((a - b).abs() < 1e-12),
                other => panic!("mismatch {other:?}"),
            }
        }
    }
}
