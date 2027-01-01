//! # Bollinger Band Width
//!
//! ```text
//! BBWidth = (upper − lower) / middle
//! ```
//!
//! Derived from [`bollinger`](crate::stocks::ta::bollinger). Default pack is Bollinger
//! **(20, 2, sample stdev)**. Width is `None` when the middle band is 0.
//!
//! ```
//! use finance_solution::stocks::ta::{bb_width, BollingerParams};
//! let c = vec![100.0; 25];
//! let s = bb_width(&c, BollingerParams::standard()).unwrap();
//! assert_eq!(s.width[19], Some(0.0));
//! ```

use crate::stocks::ta::bollinger::{BollingerParams, ValidatedBollinger};
use crate::stocks::ta::common::{opt_cell, validate_series};
use crate::stocks::ta::state::BollingerState;
use crate::util::error::FinanceResult;
use crate::{columns_with_strings, print_table_locale_opt};

/// Same pack as Bollinger; width is a derived series.
pub type BbWidthParams = BollingerParams;

#[derive(Clone, Debug, PartialEq)]
pub struct BbWidthSeries {
    pub width: Vec<Option<f64>>,
    pub params: BbWidthParams,
}

impl BbWidthSeries {
    pub fn last(&self) -> Option<f64> {
        self.width.iter().rev().find_map(|x| *x)
    }
}

/// Incremental Bollinger Band Width.
#[derive(Clone, Debug)]
pub struct BbWidthState {
    params: BbWidthParams,
    bb: BollingerState,
    last: Option<f64>,
}

impl BbWidthState {
    pub fn new(params: BbWidthParams) -> FinanceResult<Self> {
        let _ = ValidatedBollinger::new(params)?;
        Ok(Self {
            params,
            bb: BollingerState::new(params)?,
            last: None,
        })
    }

    pub fn from_history(params: BbWidthParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> BbWidthParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.bb.reset();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        let bar = self.bb.push(close)?;
        let width = bar.and_then(|b| {
            if b.middle == 0.0 {
                None
            } else {
                Some((b.upper - b.lower) / b.middle)
            }
        });
        self.last = width;
        Ok(width)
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

pub fn bb_width(closes: &[f64], params: BbWidthParams) -> FinanceResult<BbWidthSeries> {
    ValidatedBollinger::new(params)?;
    let mut st = BbWidthState::new(params)?;
    let width = st.push_bars(closes)?;
    Ok(BbWidthSeries { width, params })
}

#[derive(Clone, Debug)]
pub struct BbWidthSolution {
    series: BbWidthSeries,
    closes: Vec<f64>,
    formula: String,
}

impl BbWidthSolution {
    pub fn series(&self) -> &BbWidthSeries {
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
            ("bb_width", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.width[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{bb_width_solution, BollingerParams};
/// let c: Vec<f64> = (1..=30).map(|x| 100.0 + x as f64 * 0.2).collect();
/// let sol = bb_width_solution(&c, BollingerParams::standard()).unwrap();
/// assert!(sol.series().last().unwrap() > 0.0);
/// ```
pub fn bb_width_solution(closes: &[f64], params: BbWidthParams) -> FinanceResult<BbWidthSolution> {
    let series = bb_width(closes, params)?;
    Ok(BbWidthSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "BBWidth({}, {}): (upper − lower) / middle",
            params.period, params.num_std
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::ta::bollinger;

    #[test]
    fn matches_band_formula() {
        let c: Vec<f64> = (1..=40)
            .map(|x| 100.0 + (x as f64 * 0.3).sin() * 2.0)
            .collect();
        let p = BollingerParams::standard();
        let w = bb_width(&c, p).unwrap();
        let b = bollinger(&c, p).unwrap();
        for i in 0..c.len() {
            match (w.width[i], b.middle[i], b.upper[i], b.lower[i]) {
                (Some(width), Some(m), Some(u), Some(l)) => {
                    assert!((width - (u - l) / m).abs() < 1e-12);
                }
                (None, None, None, None) => {}
                other => panic!("mismatch {other:?}"),
            }
        }
    }

    #[test]
    fn zero_width_on_flat() {
        let s = bb_width(&vec![50.0; 25], BollingerParams::standard()).unwrap();
        assert_eq!(s.width[19], Some(0.0));
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..35).map(|i| 20.0 + i as f64 * 0.05).collect();
        let p = BollingerParams::new(10, 2.0);
        let batch = bb_width(&c, p).unwrap();
        let mut st = BbWidthState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch.width, streamed);
    }
}
