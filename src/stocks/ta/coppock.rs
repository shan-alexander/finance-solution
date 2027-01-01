//! # Coppock Curve
//!
//! Long-cycle momentum:
//!
//! ```text
//! Coppock = WMA( wma_period, ROC(roc_long) + ROC(roc_short) )
//! ```
//!
//! Default **WMA 10** of **ROC 14 + ROC 11**. ROC is in percent.
//!
//! ```
//! use finance_solution::stocks::ta::{coppock, CoppockParams};
//! let c: Vec<f64> = (1..=40).map(|x| 100.0 + x as f64).collect();
//! let s = coppock(&c, CoppockParams::standard()).unwrap();
//! assert!(s.coppock[22].is_none());
//! assert!(s.coppock[23].is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, push_wma_opt, validate_series};
use crate::stocks::ta::momentum::{MomParams, MomState};
use crate::stocks::ta::moving_average::WmaState;
use crate::util::error::FinanceResult;
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Coppock parameter pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CoppockParams {
    pub wma_period: usize,
    pub roc_long: usize,
    pub roc_short: usize,
}

impl CoppockParams {
    pub const fn new(wma_period: usize, roc_long: usize, roc_short: usize) -> Self {
        Self {
            wma_period,
            roc_long,
            roc_short,
        }
    }

    /// Classic `(10, 14, 11)`.
    pub const fn standard() -> Self {
        Self::new(10, 14, 11)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedCoppock {
    params: CoppockParams,
}

impl ValidatedCoppock {
    pub fn new(params: CoppockParams) -> FinanceResult<Self> {
        PeriodLength::new(params.wma_period)?;
        PeriodLength::new(params.roc_long)?;
        PeriodLength::new(params.roc_short)?;
        Ok(Self { params })
    }

    pub fn params(self) -> CoppockParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<CoppockSeries> {
        coppock_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoppockSeries {
    pub coppock: Vec<Option<f64>>,
    pub params: CoppockParams,
}

impl CoppockSeries {
    pub fn last(&self) -> Option<f64> {
        self.coppock.iter().rev().find_map(|x| *x)
    }
}

/// Incremental Coppock Curve.
#[derive(Clone, Debug)]
pub struct CoppockState {
    params: CoppockParams,
    roc_long: MomState,
    roc_short: MomState,
    wma: WmaState,
    last: Option<f64>,
}

impl CoppockState {
    pub fn new(params: CoppockParams) -> FinanceResult<Self> {
        let _ = ValidatedCoppock::new(params)?;
        Ok(Self {
            params,
            roc_long: MomState::new(MomParams::new(params.roc_long))?,
            roc_short: MomState::new(MomParams::new(params.roc_short))?,
            wma: WmaState::new(params.wma_period)?,
            last: None,
        })
    }

    pub fn from_history(params: CoppockParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> CoppockParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.roc_long.reset();
        self.roc_short.reset();
        self.wma.reset();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        let long = self.roc_long.push(close)?.and_then(|b| b.roc);
        let short = self.roc_short.push(close)?.and_then(|b| b.roc);
        let sum = match (long, short) {
            (Some(a), Some(b)) => Some(a + b),
            _ => None,
        };
        let out = push_wma_opt(&mut self.wma, sum)?;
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

pub fn coppock(closes: &[f64], params: CoppockParams) -> FinanceResult<CoppockSeries> {
    ValidatedCoppock::new(params)?.compute(closes)
}

fn coppock_validated(closes: &[f64], eng: ValidatedCoppock) -> FinanceResult<CoppockSeries> {
    let mut st = CoppockState::new(eng.params)?;
    let coppock = st.push_bars(closes)?;
    Ok(CoppockSeries {
        coppock,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct CoppockSolution {
    series: CoppockSeries,
    closes: Vec<f64>,
    formula: String,
}

impl CoppockSolution {
    pub fn series(&self) -> &CoppockSeries {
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
            ("coppock", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.coppock[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{coppock_solution, CoppockParams};
/// let c: Vec<f64> = (1..=40).map(|x| 80.0 + x as f64 * 0.5).collect();
/// let sol = coppock_solution(&c, CoppockParams::standard()).unwrap();
/// assert!(sol.series().last().unwrap() > 0.0);
/// ```
pub fn coppock_solution(closes: &[f64], params: CoppockParams) -> FinanceResult<CoppockSolution> {
    let series = coppock(closes, params)?;
    Ok(CoppockSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "Coppock: WMA({}, ROC({}) + ROC({}))",
            params.wma_period, params.roc_long, params.roc_short
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmup_index() {
        let c: Vec<f64> = (1..=40).map(|x| 100.0 + x as f64).collect();
        let s = coppock(&c, CoppockParams::standard()).unwrap();
        // ROC 14 first at index 14; WMA 10 needs 10 sums → index 23
        assert!(s.coppock[22].is_none());
        assert!(s.coppock[23].is_some());
    }

    #[test]
    fn rising_positive() {
        let c: Vec<f64> = (1..=40).map(|x| 50.0 + x as f64).collect();
        assert!(
            coppock(&c, CoppockParams::standard())
                .unwrap()
                .last()
                .unwrap()
                > 0.0
        );
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..45)
            .map(|i| 40.0 + (i as f64 * 0.25).sin() * 3.0 + i as f64 * 0.05)
            .collect();
        let p = CoppockParams::new(5, 8, 6);
        let batch = coppock(&c, p).unwrap();
        let mut st = CoppockState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch.coppock, streamed);
    }
}
