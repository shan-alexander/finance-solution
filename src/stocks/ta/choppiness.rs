//! # Choppiness Index
//!
//! Measures whether the market is trending or ranging:
//!
//! ```text
//! CHOP = 100 * log10( Σ TR(1) / (HH − LL) ) / log10(period)
//! ```
//!
//! Default **period 14**. High readings (~61.8+) are choppy; low readings (~38.2−) are trendy.
//! `period` must be ≥ 2. Flat range (`HH == LL`) → `None`.
//!
//! ```
//! use finance_solution::stocks::ta::{choppiness, ChoppinessParams};
//! let h: Vec<f64> = (1..=20).map(|x| 10.0 + x as f64).collect();
//! let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
//! let c: Vec<f64> = h.iter().map(|x| x - 0.4).collect();
//! let s = choppiness(&h, &l, &c, ChoppinessParams::period_14()).unwrap();
//! assert!(s.chop[12].is_none());
//! assert!(s.chop[13].is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, require_hlc, require_hlc_bar, true_range};
use crate::stocks::ta::ring::{RingF64, SlidingMax, SlidingMin};
use crate::util::error::{FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Choppiness lookback pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChoppinessParams {
    pub period: usize,
}

impl ChoppinessParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    pub const fn period_14() -> Self {
        Self { period: 14 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedChoppiness {
    params: ChoppinessParams,
}

impl ValidatedChoppiness {
    pub fn new(params: ChoppinessParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        if params.period < 2 {
            return Err(FinanceError::Unsolvable {
                message: "Choppiness requires period >= 2",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> ChoppinessParams {
        self.params
    }

    pub fn compute(
        self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<ChoppinessSeries> {
        choppiness_validated(high, low, close, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChoppinessSeries {
    pub chop: Vec<Option<f64>>,
    pub params: ChoppinessParams,
}

impl ChoppinessSeries {
    pub fn last(&self) -> Option<f64> {
        self.chop.iter().rev().find_map(|x| *x)
    }
}

/// Incremental Choppiness Index.
#[derive(Clone, Debug)]
pub struct ChoppinessState {
    params: ChoppinessParams,
    prev_close: Option<f64>,
    tr: RingF64,
    hh: SlidingMax,
    ll: SlidingMin,
    last: Option<f64>,
}

impl ChoppinessState {
    pub fn new(params: ChoppinessParams) -> FinanceResult<Self> {
        let _ = ValidatedChoppiness::new(params)?;
        Ok(Self {
            params,
            prev_close: None,
            tr: RingF64::with_capacity(params.period),
            hh: SlidingMax::with_window(params.period),
            ll: SlidingMin::with_window(params.period),
            last: None,
        })
    }

    pub fn from_history(
        params: ChoppinessParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close)?;
        Ok(s)
    }

    pub fn params(&self) -> ChoppinessParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev_close = None;
        self.tr.clear();
        self.hh.clear();
        self.ll.clear();
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64, close: f64) -> FinanceResult<Option<f64>> {
        require_hlc_bar(high, low, close)?;
        let tr = true_range(high, low, self.prev_close);
        self.prev_close = Some(close);
        let _ = self.tr.push(tr);
        let hh = self.hh.push(high).unwrap();
        let ll = self.ll.push(low).unwrap();
        let out = if self.tr.is_full() {
            let range = hh - ll;
            if range <= 0.0 {
                None
            } else {
                let n = self.params.period as f64;
                Some(100.0 * (self.tr.sum() / range).log10() / n.log10())
            }
        } else {
            None
        };
        self.last = out;
        Ok(out)
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Vec<Option<f64>>> {
        require_hlc(high, low, close)?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i], close[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        self.last
    }
}

pub fn choppiness(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: ChoppinessParams,
) -> FinanceResult<ChoppinessSeries> {
    ValidatedChoppiness::new(params)?.compute(high, low, close)
}

fn choppiness_validated(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    eng: ValidatedChoppiness,
) -> FinanceResult<ChoppinessSeries> {
    let mut st = ChoppinessState::new(eng.params)?;
    let chop = st.push_bars(high, low, close)?;
    Ok(ChoppinessSeries {
        chop,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct ChoppinessSolution {
    series: ChoppinessSeries,
    close: Vec<f64>,
    formula: String,
}

impl ChoppinessSolution {
    pub fn series(&self) -> &ChoppinessSeries {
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
            ("chop", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.chop[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{choppiness_solution, ChoppinessParams};
/// let h: Vec<f64> = (1..=20).map(|x| 15.0 + x as f64).collect();
/// let l: Vec<f64> = h.iter().map(|x| x - 0.8).collect();
/// let c: Vec<f64> = h.iter().map(|x| x - 0.3).collect();
/// let sol = choppiness_solution(&h, &l, &c, ChoppinessParams::period_14()).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn choppiness_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: ChoppinessParams,
) -> FinanceResult<ChoppinessSolution> {
    let series = choppiness(high, low, close, params)?;
    Ok(ChoppinessSolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "CHOP({}): 100 * log10(sum(TR) / (HH − LL)) / log10(period)",
            params.period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(n: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let h: Vec<f64> = (1..=n).map(|x| 10.0 + x as f64).collect();
        let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
        let c: Vec<f64> = h.iter().map(|x| x - 0.4).collect();
        (h, l, c)
    }

    #[test]
    fn warmup_and_range() {
        let (h, l, c) = sample(20);
        let s = choppiness(&h, &l, &c, ChoppinessParams::period_14()).unwrap();
        assert!(s.chop[12].is_none());
        let v = s.chop[13].unwrap();
        assert!(v.is_finite());
        assert!(v > 0.0);
    }

    #[test]
    fn period_one_err() {
        assert!(ChoppinessState::new(ChoppinessParams::new(1)).is_err());
    }

    #[test]
    fn state_parity() {
        let (h, l, c) = sample(24);
        let p = ChoppinessParams::new(8);
        let batch = choppiness(&h, &l, &c, p).unwrap();
        let mut st = ChoppinessState::new(p).unwrap();
        let streamed = st.push_bars(&h, &l, &c).unwrap();
        assert_eq!(batch.chop, streamed);
    }
}
