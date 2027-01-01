//! # Ease of Movement (EOM)
//!
//! Richard Arms:
//!
//! ```text
//! distance = midpoint − prior midpoint          // midpoint = (high + low) / 2
//! box      = (volume / divisor) / (high − low)
//! raw EOM  = distance / box
//! EOM      = SMA(raw EOM, period)
//! ```
//!
//! Default **period 14**, **divisor 100_000_000** (TradingView Arms example).
//! First bar has no prior midpoint. Zero range or zero volume → raw EOM `None`,
//! which delays the SMA until `period` defined raw samples exist.
//!
//! ```
//! use finance_solution::stocks::ta::{ease_of_movement, EomParams};
//! let h = [10.0, 12.0, 13.0];
//! let l = [8.0, 10.0, 11.0];
//! let v = [100_000_000.0, 100_000_000.0, 100_000_000.0];
//! let s = ease_of_movement(&h, &l, &v, EomParams::new(1, 100_000_000.0)).unwrap();
//! assert!(s.eom[0].is_none());
//! assert!(s.eom[1].is_some());
//! ```

use crate::stocks::ta::common::{
    opt_cell, require_same_len, validate_positive_volume, validate_series,
};
use crate::stocks::ta::moving_average::SmaState;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Ease of Movement pack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EomParams {
    pub period: usize,
    pub divisor: f64,
}

impl EomParams {
    pub const fn new(period: usize, divisor: f64) -> Self {
        Self { period, divisor }
    }

    /// Common 14-bar EOM with Arms / TradingView divisor `1e8`.
    pub const fn period_14() -> Self {
        Self {
            period: 14,
            divisor: 100_000_000.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidatedEom {
    params: EomParams,
}

impl ValidatedEom {
    pub fn new(params: EomParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        require_finite("divisor", params.divisor)?;
        if params.divisor <= 0.0 {
            return Err(FinanceError::Unsolvable {
                message: "EOM divisor must be > 0",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> EomParams {
        self.params
    }

    pub fn compute(self, high: &[f64], low: &[f64], volume: &[f64]) -> FinanceResult<EomSeries> {
        eom_validated(high, low, volume, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EomSeries {
    pub eom: Vec<Option<f64>>,
    pub params: EomParams,
}

impl EomSeries {
    pub fn last(&self) -> Option<f64> {
        self.eom.iter().rev().find_map(|x| *x)
    }
}

/// Incremental Ease of Movement.
#[derive(Clone, Debug)]
pub struct EomState {
    params: EomParams,
    prev_mid: Option<f64>,
    sma: SmaState,
    last: Option<f64>,
}

impl EomState {
    pub fn new(params: EomParams) -> FinanceResult<Self> {
        let _ = ValidatedEom::new(params)?;
        Ok(Self {
            params,
            prev_mid: None,
            sma: SmaState::new(params.period)?,
            last: None,
        })
    }

    pub fn from_history(
        params: EomParams,
        high: &[f64],
        low: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, volume)?;
        Ok(s)
    }

    pub fn params(&self) -> EomParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev_mid = None;
        self.sma.reset();
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64, volume: f64) -> FinanceResult<Option<f64>> {
        require_finite("high", high)?;
        require_finite("low", low)?;
        require_finite("volume", volume)?;
        if high < low {
            return Err(FinanceError::InvalidCashflow {
                message: "high must be >= low for each bar",
            });
        }
        if volume < 0.0 {
            return Err(FinanceError::InvalidCashflow {
                message: "volume must be non-negative",
            });
        }
        let mid = 0.5 * (high + low);
        let raw = match self.prev_mid {
            None => {
                self.prev_mid = Some(mid);
                self.last = None;
                return Ok(None);
            }
            Some(prev) => {
                let range = high - low;
                if range == 0.0 || volume == 0.0 {
                    None
                } else {
                    let distance = mid - prev;
                    let box_ratio = (volume / self.params.divisor) / range;
                    Some(distance / box_ratio)
                }
            }
        };
        self.prev_mid = Some(mid);
        let val = match raw {
            Some(x) => self.sma.push(x)?,
            None => {
                // A hole breaks the SMA window; restart warm-up.
                self.sma.reset();
                None
            }
        };
        self.last = val;
        Ok(val)
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Vec<Option<f64>>> {
        validate_series("high", high)?;
        validate_series("low", low)?;
        validate_positive_volume(volume)?;
        require_same_len(high, low, "high/low")?;
        require_same_len(high, volume, "high/volume")?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i], volume[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        self.last
    }
}

pub fn ease_of_movement(
    high: &[f64],
    low: &[f64],
    volume: &[f64],
    params: EomParams,
) -> FinanceResult<EomSeries> {
    ValidatedEom::new(params)?.compute(high, low, volume)
}

fn eom_validated(
    high: &[f64],
    low: &[f64],
    volume: &[f64],
    eng: ValidatedEom,
) -> FinanceResult<EomSeries> {
    let mut st = EomState::new(eng.params)?;
    let eom = st.push_bars(high, low, volume)?;
    Ok(EomSeries {
        eom,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct EomSolution {
    series: EomSeries,
    high: Vec<f64>,
    low: Vec<f64>,
    volume: Vec<f64>,
    formula: String,
}

impl EomSolution {
    pub fn series(&self) -> &EomSeries {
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
            ("volume", "f", true),
            ("eom", "f", true),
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
                    self.volume[i].to_string(),
                    opt_cell(self.series.eom[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{ease_of_movement_solution, EomParams};
/// let h = [10.0, 11.0, 12.0];
/// let l = [9.0, 10.0, 11.0];
/// let v = [1e8, 1e8, 1e8];
/// let sol = ease_of_movement_solution(&h, &l, &v, EomParams::new(1, 1e8)).unwrap();
/// assert!(sol.series().eom[1].is_some());
/// ```
pub fn ease_of_movement_solution(
    high: &[f64],
    low: &[f64],
    volume: &[f64],
    params: EomParams,
) -> FinanceResult<EomSolution> {
    let series = ease_of_movement(high, low, volume, params)?;
    Ok(EomSolution {
        series,
        high: high.to_vec(),
        low: low.to_vec(),
        volume: volume.to_vec(),
        formula: format!(
            "EOM = SMA({}, distance / ((volume/{}) / range))",
            params.period, params.divisor
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_bar_none_then_defined() {
        let h = [10.0, 12.0, 13.0];
        let l = [8.0, 10.0, 11.0];
        let v = [1e8, 1e8, 1e8];
        let s = ease_of_movement(&h, &l, &v, EomParams::new(1, 1e8)).unwrap();
        assert!(s.eom[0].is_none());
        // mid 9 → 11, distance 2; range 2; box = (1e8/1e8)/2 = 0.5; raw = 4
        assert!((s.eom[1].unwrap() - 4.0).abs() < 1e-12);
    }

    #[test]
    fn sma_warmup() {
        let h: Vec<f64> = (1..=8).map(|x| 10.0 + x as f64).collect();
        let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
        let v = vec![1e8; 8];
        let s = ease_of_movement(&h, &l, &v, EomParams::new(3, 1e8)).unwrap();
        assert!(s.eom[2].is_none());
        assert!(s.eom[3].is_some());
    }

    #[test]
    fn rejects_bad_divisor() {
        assert!(EomState::new(EomParams::new(14, 0.0)).is_err());
    }

    #[test]
    fn state_parity() {
        let h = [10.0, 10.5, 10.2, 10.8, 11.0, 10.7];
        let l = [9.5, 10.0, 9.8, 10.2, 10.4, 10.1];
        let v = [1e6, 1.2e6, 0.9e6, 1.1e6, 1.3e6, 1.0e6];
        let p = EomParams::new(3, 1e6);
        let batch = ease_of_movement(&h, &l, &v, p).unwrap();
        let mut st = EomState::new(p).unwrap();
        let streamed = st.push_bars(&h, &l, &v).unwrap();
        for i in 0..h.len() {
            assert_eq!(batch.eom[i], streamed[i]);
        }
    }
}
