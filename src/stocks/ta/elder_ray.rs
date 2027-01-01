//! # Elder-Ray
//!
//! Bull / Bear power versus an EMA of close:
//!
//! ```text
//! Bull Power = high − EMA(close, period)
//! Bear Power = low  − EMA(close, period)
//! ```
//!
//! Default **period 13**.
//!
//! ```
//! use finance_solution::stocks::ta::{elder_ray, ElderRayParams};
//! let h: Vec<f64> = (1..=20).map(|x| 10.0 + x as f64).collect();
//! let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
//! let c: Vec<f64> = h.iter().map(|x| x - 0.4).collect();
//! let s = elder_ray(&h, &l, &c, ElderRayParams::period_13()).unwrap();
//! assert!(s.bull[11].is_none());
//! assert!(s.bull[12].is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, require_hlc, require_hlc_bar};
use crate::stocks::ta::moving_average::EmaState;
use crate::util::error::FinanceResult;
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Elder-Ray EMA lookback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElderRayParams {
    pub period: usize,
}

impl ElderRayParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    pub const fn period_13() -> Self {
        Self { period: 13 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedElderRay {
    params: ElderRayParams,
}

impl ValidatedElderRay {
    pub fn new(params: ElderRayParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> ElderRayParams {
        self.params
    }

    pub fn compute(
        self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<ElderRaySeries> {
        elder_ray_validated(high, low, close, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ElderRaySeries {
    pub bull: Vec<Option<f64>>,
    pub bear: Vec<Option<f64>>,
    pub params: ElderRayParams,
}

/// One-bar Elder-Ray output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElderRayBar {
    pub bull: f64,
    pub bear: f64,
}

/// Incremental Elder-Ray.
#[derive(Clone, Debug)]
pub struct ElderRayState {
    params: ElderRayParams,
    ema: EmaState,
    last: Option<ElderRayBar>,
}

impl ElderRayState {
    pub fn new(params: ElderRayParams) -> FinanceResult<Self> {
        let _ = ValidatedElderRay::new(params)?;
        Ok(Self {
            params,
            ema: EmaState::new(params.period)?,
            last: None,
        })
    }

    pub fn from_history(
        params: ElderRayParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close)?;
        Ok(s)
    }

    pub fn params(&self) -> ElderRayParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.ema.reset();
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64, close: f64) -> FinanceResult<Option<ElderRayBar>> {
        require_hlc_bar(high, low, close)?;
        let bar = self.ema.push(close)?.map(|ema| ElderRayBar {
            bull: high - ema,
            bear: low - ema,
        });
        self.last = bar;
        Ok(bar)
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Vec<Option<ElderRayBar>>> {
        require_hlc(high, low, close)?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i], close[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<ElderRayBar> {
        self.last
    }
}

pub fn elder_ray(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: ElderRayParams,
) -> FinanceResult<ElderRaySeries> {
    ValidatedElderRay::new(params)?.compute(high, low, close)
}

fn elder_ray_validated(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    eng: ValidatedElderRay,
) -> FinanceResult<ElderRaySeries> {
    let mut st = ElderRayState::new(eng.params)?;
    let bars = st.push_bars(high, low, close)?;
    Ok(ElderRaySeries {
        bull: bars.iter().map(|b| b.map(|x| x.bull)).collect(),
        bear: bars.iter().map(|b| b.map(|x| x.bear)).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct ElderRaySolution {
    series: ElderRaySeries,
    close: Vec<f64>,
    formula: String,
}

impl ElderRaySolution {
    pub fn series(&self) -> &ElderRaySeries {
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
            ("bull", "f", true),
            ("bear", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.bull[i]),
                    opt_cell(self.series.bear[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{elder_ray_solution, ElderRayParams};
/// let h: Vec<f64> = (1..=20).map(|x| 20.0 + x as f64).collect();
/// let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
/// let c: Vec<f64> = h.iter().map(|x| x - 0.5).collect();
/// let sol = elder_ray_solution(&h, &l, &c, ElderRayParams::period_13()).unwrap();
/// assert!(sol.series().bull[19].is_some());
/// ```
pub fn elder_ray_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: ElderRayParams,
) -> FinanceResult<ElderRaySolution> {
    let series = elder_ray(high, low, close, params)?;
    Ok(ElderRaySolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "Elder-Ray({}): bull = high − EMA(close); bear = low − EMA(close)",
            params.period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::ta::ema;

    fn sample(n: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let h: Vec<f64> = (1..=n).map(|x| 10.0 + x as f64).collect();
        let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
        let c: Vec<f64> = h.iter().map(|x| x - 0.4).collect();
        (h, l, c)
    }

    #[test]
    fn matches_ema_definition() {
        let (h, l, c) = sample(20);
        let s = elder_ray(&h, &l, &c, ElderRayParams::new(5)).unwrap();
        let e = ema(&c, 5).unwrap();
        for i in 0..c.len() {
            match (s.bull[i], e[i]) {
                (Some(b), Some(ema)) => {
                    assert!((b - (h[i] - ema)).abs() < 1e-12);
                    assert!((s.bear[i].unwrap() - (l[i] - ema)).abs() < 1e-12);
                }
                (None, None) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn state_parity() {
        let (h, l, c) = sample(24);
        let p = ElderRayParams::period_13();
        let batch = elder_ray(&h, &l, &c, p).unwrap();
        let mut st = ElderRayState::new(p).unwrap();
        let streamed = st.push_bars(&h, &l, &c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.bull[i], streamed[i].map(|b| b.bull));
            assert_eq!(batch.bear[i], streamed[i].map(|b| b.bear));
        }
    }
}
