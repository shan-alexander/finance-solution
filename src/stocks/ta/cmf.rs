//! # Chaikin Money Flow (CMF)
//!
//! Volume-weighted average of the close-location value over `period` bars:
//!
//! ```text
//! CMF = Σ(CLV × volume, N) / Σ(volume, N)
//! ```
//!
//! Default **period 20**. Warm-up: first `period − 1` bars are `None`.
//! If the window volume sums to 0, CMF is `None`.
//!
//! ```
//! use finance_solution::stocks::ta::{cmf, CmfParams};
//! let h = [10.0, 10.0, 10.0];
//! let l = [8.0, 8.0, 8.0];
//! let c = [10.0, 10.0, 10.0]; // CLV = 1 every bar
//! let v = [100.0, 100.0, 100.0];
//! let s = cmf(&h, &l, &c, &v, CmfParams::new(3)).unwrap();
//! assert!(s.cmf[1].is_none());
//! assert!((s.cmf[2].unwrap() - 1.0).abs() < 1e-12);
//! ```

use crate::stocks::ta::ad::close_location_value;
use crate::stocks::ta::common::{
    opt_cell, require_hlc, require_same_len, validate_positive_volume,
};
use crate::stocks::ta::ring::RingF64;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CmfParams {
    pub period: usize,
}

impl CmfParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    /// Common 20-bar Chaikin Money Flow.
    pub const fn period_20() -> Self {
        Self { period: 20 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedCmf {
    params: CmfParams,
}

impl ValidatedCmf {
    pub fn new(params: CmfParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> CmfParams {
        self.params
    }

    pub fn compute(
        self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<CmfSeries> {
        cmf_validated(high, low, close, volume, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CmfSeries {
    pub cmf: Vec<Option<f64>>,
    pub params: CmfParams,
}

impl CmfSeries {
    pub fn last(&self) -> Option<f64> {
        self.cmf.iter().rev().find_map(|x| *x)
    }
}

/// Incremental CMF. After warm-up each [`push`](Self::push) is O(1).
#[derive(Clone, Debug)]
pub struct CmfState {
    params: CmfParams,
    mfv: RingF64,
    vol: RingF64,
    last: Option<f64>,
}

impl CmfState {
    pub fn new(params: CmfParams) -> FinanceResult<Self> {
        let _ = ValidatedCmf::new(params)?;
        Ok(Self {
            params,
            mfv: RingF64::with_capacity(params.period),
            vol: RingF64::with_capacity(params.period),
            last: None,
        })
    }

    pub fn from_history(
        params: CmfParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close, volume)?;
        Ok(s)
    }

    pub fn params(&self) -> CmfParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.mfv.clear();
        self.vol.clear();
        self.last = None;
    }

    pub fn push(
        &mut self,
        high: f64,
        low: f64,
        close: f64,
        volume: f64,
    ) -> FinanceResult<Option<f64>> {
        require_finite("high", high)?;
        require_finite("low", low)?;
        require_finite("close", close)?;
        require_finite("volume", volume)?;
        if high < low {
            return Err(FinanceError::InvalidCashflow {
                message: "high must be >= low for each bar",
            });
        }
        if close < low || close > high {
            return Err(FinanceError::InvalidCashflow {
                message: "close must lie in [low, high] for each bar",
            });
        }
        if volume < 0.0 {
            return Err(FinanceError::InvalidCashflow {
                message: "volume must be non-negative",
            });
        }
        let _ = self
            .mfv
            .push(close_location_value(high, low, close) * volume);
        let _ = self.vol.push(volume);
        if !self.mfv.is_full() {
            self.last = None;
            return Ok(None);
        }
        let denom = self.vol.sum();
        let val = if denom == 0.0 {
            None
        } else {
            Some(self.mfv.sum() / denom)
        };
        self.last = val;
        Ok(val)
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Vec<Option<f64>>> {
        require_hlc(high, low, close)?;
        validate_positive_volume(volume)?;
        require_same_len(high, volume, "high/volume")?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i], close[i], volume[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<f64> {
        self.last
    }
}

pub fn cmf(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: CmfParams,
) -> FinanceResult<CmfSeries> {
    ValidatedCmf::new(params)?.compute(high, low, close, volume)
}

fn cmf_validated(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    eng: ValidatedCmf,
) -> FinanceResult<CmfSeries> {
    let mut st = CmfState::new(eng.params)?;
    let cmf = st.push_bars(high, low, close, volume)?;
    Ok(CmfSeries {
        cmf,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct CmfSolution {
    series: CmfSeries,
    close: Vec<f64>,
    formula: String,
}

impl CmfSolution {
    pub fn series(&self) -> &CmfSeries {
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
            ("cmf", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.cmf[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{cmf_solution, CmfParams};
/// let h = [11.0, 12.0, 11.5, 13.0];
/// let l = [9.0, 10.0, 10.0, 11.0];
/// let c = [10.0, 11.5, 10.5, 12.0];
/// let v = [100.0, 80.0, 40.0, 70.0];
/// let sol = cmf_solution(&h, &l, &c, &v, CmfParams::new(3)).unwrap();
/// assert!(sol.series().cmf[2].is_some());
/// ```
pub fn cmf_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: CmfParams,
) -> FinanceResult<CmfSolution> {
    let series = cmf(high, low, close, volume, params)?;
    Ok(CmfSolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "CMF({}): Σ(CLV×volume) / Σ(volume) over {} bars",
            params.period, params.period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_at_high_is_one() {
        let h = [10.0, 10.0, 10.0];
        let l = [8.0, 8.0, 8.0];
        let c = [10.0, 10.0, 10.0];
        let v = [100.0, 50.0, 25.0];
        let s = cmf(&h, &l, &c, &v, CmfParams::new(3)).unwrap();
        assert!(s.cmf[1].is_none());
        assert!((s.cmf[2].unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn zero_volume_window_is_none() {
        let h = [10.0, 10.0];
        let l = [8.0, 8.0];
        let c = [9.0, 9.0];
        let v = [0.0, 0.0];
        let s = cmf(&h, &l, &c, &v, CmfParams::new(2)).unwrap();
        assert!(s.cmf[1].is_none());
    }

    #[test]
    fn state_parity() {
        let h = [11.0, 12.0, 11.5, 13.0, 12.5];
        let l = [9.0, 10.0, 10.0, 11.0, 11.0];
        let c = [10.0, 11.5, 10.5, 12.0, 12.0];
        let v = [100.0, 80.0, 40.0, 70.0, 90.0];
        let p = CmfParams::new(3);
        let batch = cmf(&h, &l, &c, &v, p).unwrap();
        let mut st = CmfState::new(p).unwrap();
        let streamed = st.push_bars(&h, &l, &c, &v).unwrap();
        for i in 0..h.len() {
            assert_eq!(batch.cmf[i], streamed[i]);
        }
    }

    #[test]
    fn rejects_zero_period() {
        assert!(CmfState::new(CmfParams::new(0)).is_err());
    }
}
