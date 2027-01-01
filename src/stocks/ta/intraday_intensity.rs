//! # Intraday Intensity and Intraday Intensity Percent
//!
//! ```text
//! III  = ((2×close − high − low) / (high − low)) × volume     // 0 if high == low
//! II%  = 100 × Σ(III, N) / Σ(volume, N)
//! ```
//!
//! Default II% period **21** (TWS). If the window volume sums to 0, II% is `None`.
//!
//! ```
//! use finance_solution::stocks::ta::{intraday_intensity, IntradayIntensityParams};
//! let h = [10.0, 12.0];
//! let l = [8.0, 10.0];
//! let c = [10.0, 12.0]; // close at high → multiplier +1
//! let v = [100.0, 50.0];
//! let s = intraday_intensity(&h, &l, &c, &v, IntradayIntensityParams::raw()).unwrap();
//! assert!((s.iii[0].unwrap() - 100.0).abs() < 1e-12);
//! assert!((s.iii[1].unwrap() - 50.0).abs() < 1e-12);
//! ```

use crate::stocks::ta::ad::close_location_value;
use crate::stocks::ta::common::{
    opt_cell, require_hlc, require_hlc_bar, require_same_len, validate_positive_volume,
};
use crate::stocks::ta::ring::RingF64;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Intraday Intensity pack. `period == 1` is raw III; `period > 1` still emits raw III
/// on [`intraday_intensity`] and is the II% lookback for [`intraday_intensity_pct`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IntradayIntensityParams {
    pub period: usize,
}

impl IntradayIntensityParams {
    pub const fn new(period: usize) -> Self {
        Self { period }
    }

    /// Per-bar Intraday Intensity (no percent window).
    pub const fn raw() -> Self {
        Self { period: 1 }
    }

    /// TWS Intraday Intensity Percent default.
    pub const fn period_21() -> Self {
        Self { period: 21 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedIntradayIntensity {
    params: IntradayIntensityParams,
}

impl ValidatedIntradayIntensity {
    pub fn new(params: IntradayIntensityParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        Ok(Self { params })
    }

    pub fn params(self) -> IntradayIntensityParams {
        self.params
    }

    pub fn compute(
        self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<IntradayIntensitySeries> {
        iii_validated(high, low, close, volume, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntradayIntensitySeries {
    pub iii: Vec<Option<f64>>,
    pub params: IntradayIntensityParams,
}

impl IntradayIntensitySeries {
    pub fn last(&self) -> Option<f64> {
        self.iii.iter().rev().find_map(|x| *x)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntradayIntensityPctSeries {
    pub ii_pct: Vec<Option<f64>>,
    pub params: IntradayIntensityParams,
}

impl IntradayIntensityPctSeries {
    pub fn last(&self) -> Option<f64> {
        self.ii_pct.iter().rev().find_map(|x| *x)
    }
}

/// Incremental raw Intraday Intensity. Each [`push`](Self::push) is O(1).
#[derive(Clone, Debug)]
pub struct IntradayIntensityState {
    params: IntradayIntensityParams,
    last: Option<f64>,
}

impl IntradayIntensityState {
    pub fn new(params: IntradayIntensityParams) -> FinanceResult<Self> {
        let _ = ValidatedIntradayIntensity::new(params)?;
        Ok(Self { params, last: None })
    }

    pub fn from_history(
        params: IntradayIntensityParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close, volume)?;
        Ok(s)
    }

    pub fn params(&self) -> IntradayIntensityParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.last = None;
    }

    pub fn push(
        &mut self,
        high: f64,
        low: f64,
        close: f64,
        volume: f64,
    ) -> FinanceResult<Option<f64>> {
        require_hlc_bar(high, low, close)?;
        require_finite("volume", volume)?;
        if volume < 0.0 {
            return Err(FinanceError::InvalidCashflow {
                message: "volume must be non-negative",
            });
        }
        let iii = close_location_value(high, low, close) * volume;
        self.last = Some(iii);
        Ok(Some(iii))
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

/// Incremental Intraday Intensity Percent.
#[derive(Clone, Debug)]
pub struct IntradayIntensityPctState {
    params: IntradayIntensityParams,
    iii: RingF64,
    vol: RingF64,
    last: Option<f64>,
}

impl IntradayIntensityPctState {
    pub fn new(params: IntradayIntensityParams) -> FinanceResult<Self> {
        let _ = ValidatedIntradayIntensity::new(params)?;
        Ok(Self {
            params,
            iii: RingF64::with_capacity(params.period),
            vol: RingF64::with_capacity(params.period),
            last: None,
        })
    }

    pub fn from_history(
        params: IntradayIntensityParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close, volume)?;
        Ok(s)
    }

    pub fn params(&self) -> IntradayIntensityParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.iii.clear();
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
        require_hlc_bar(high, low, close)?;
        require_finite("volume", volume)?;
        if volume < 0.0 {
            return Err(FinanceError::InvalidCashflow {
                message: "volume must be non-negative",
            });
        }
        let _ = self
            .iii
            .push(close_location_value(high, low, close) * volume);
        let _ = self.vol.push(volume);
        if !self.iii.is_full() {
            self.last = None;
            return Ok(None);
        }
        let denom = self.vol.sum();
        let val = if denom == 0.0 {
            None
        } else {
            Some(100.0 * self.iii.sum() / denom)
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

pub fn intraday_intensity(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: IntradayIntensityParams,
) -> FinanceResult<IntradayIntensitySeries> {
    ValidatedIntradayIntensity::new(params)?.compute(high, low, close, volume)
}

pub fn intraday_intensity_pct(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: IntradayIntensityParams,
) -> FinanceResult<IntradayIntensityPctSeries> {
    let _ = ValidatedIntradayIntensity::new(params)?;
    let mut st = IntradayIntensityPctState::new(params)?;
    let ii_pct = st.push_bars(high, low, close, volume)?;
    Ok(IntradayIntensityPctSeries { ii_pct, params })
}

fn iii_validated(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    eng: ValidatedIntradayIntensity,
) -> FinanceResult<IntradayIntensitySeries> {
    let mut st = IntradayIntensityState::new(eng.params)?;
    let iii = st.push_bars(high, low, close, volume)?;
    Ok(IntradayIntensitySeries {
        iii,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct IntradayIntensitySolution {
    series: IntradayIntensitySeries,
    close: Vec<f64>,
    volume: Vec<f64>,
    formula: String,
}

impl IntradayIntensitySolution {
    pub fn series(&self) -> &IntradayIntensitySeries {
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
            ("iii", "f", true),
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
                    opt_cell(self.series.iii[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

#[derive(Clone, Debug)]
pub struct IntradayIntensityPctSolution {
    series: IntradayIntensityPctSeries,
    close: Vec<f64>,
    formula: String,
}

impl IntradayIntensityPctSolution {
    pub fn series(&self) -> &IntradayIntensityPctSeries {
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
            ("ii_pct", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.ii_pct[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{intraday_intensity_solution, IntradayIntensityParams};
/// let h = [10.0];
/// let l = [8.0];
/// let c = [9.0];
/// let v = [100.0];
/// let sol = intraday_intensity_solution(&h, &l, &c, &v, IntradayIntensityParams::raw()).unwrap();
/// assert!(sol.series().iii[0].is_some());
/// ```
pub fn intraday_intensity_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: IntradayIntensityParams,
) -> FinanceResult<IntradayIntensitySolution> {
    let series = intraday_intensity(high, low, close, volume, params)?;
    Ok(IntradayIntensitySolution {
        series,
        close: close.to_vec(),
        volume: volume.to_vec(),
        formula: "III = ((2×close − high − low) / (high − low)) × volume".to_string(),
    })
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{intraday_intensity_pct_solution, IntradayIntensityParams};
/// let h = [10.0, 10.0, 10.0];
/// let l = [8.0, 8.0, 8.0];
/// let c = [10.0, 10.0, 10.0];
/// let v = [100.0, 100.0, 100.0];
/// let sol = intraday_intensity_pct_solution(&h, &l, &c, &v, IntradayIntensityParams::new(3)).unwrap();
/// assert!((sol.series().ii_pct[2].unwrap() - 100.0).abs() < 1e-12);
/// ```
pub fn intraday_intensity_pct_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: IntradayIntensityParams,
) -> FinanceResult<IntradayIntensityPctSolution> {
    let series = intraday_intensity_pct(high, low, close, volume, params)?;
    Ok(IntradayIntensityPctSolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "II% = 100 × Σ(III, {}) / Σ(volume, {})",
            params.period, params.period
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_at_high_is_plus_volume() {
        let h = [10.0, 12.0];
        let l = [8.0, 10.0];
        let c = [10.0, 12.0];
        let v = [100.0, 50.0];
        let s = intraday_intensity(&h, &l, &c, &v, IntradayIntensityParams::raw()).unwrap();
        assert!((s.iii[0].unwrap() - 100.0).abs() < 1e-12);
        assert!((s.iii[1].unwrap() - 50.0).abs() < 1e-12);
    }

    #[test]
    fn pct_matches_cmf_scale() {
        let h = [10.0, 10.0, 10.0];
        let l = [8.0, 8.0, 8.0];
        let c = [10.0, 10.0, 10.0];
        let v = [100.0, 100.0, 100.0];
        let s = intraday_intensity_pct(&h, &l, &c, &v, IntradayIntensityParams::new(3)).unwrap();
        assert!(s.ii_pct[1].is_none());
        assert!((s.ii_pct[2].unwrap() - 100.0).abs() < 1e-12);
    }

    #[test]
    fn zero_volume_window_is_none() {
        let h = [10.0, 10.0];
        let l = [8.0, 8.0];
        let c = [9.0, 9.0];
        let v = [0.0, 0.0];
        let s = intraday_intensity_pct(&h, &l, &c, &v, IntradayIntensityParams::new(2)).unwrap();
        assert!(s.ii_pct[1].is_none());
    }

    #[test]
    fn state_parity() {
        let h = [10.0, 10.4, 10.2, 10.8];
        let l = [9.5, 9.9, 9.8, 10.1];
        let c = [9.8, 10.3, 10.0, 10.6];
        let v = [100.0, 80.0, 90.0, 70.0];
        let p = IntradayIntensityParams::new(3);
        let raw = intraday_intensity(&h, &l, &c, &v, p).unwrap();
        let mut raw_st = IntradayIntensityState::new(p).unwrap();
        let raw_stream = raw_st.push_bars(&h, &l, &c, &v).unwrap();
        let pct = intraday_intensity_pct(&h, &l, &c, &v, p).unwrap();
        let mut pct_st = IntradayIntensityPctState::new(p).unwrap();
        let pct_stream = pct_st.push_bars(&h, &l, &c, &v).unwrap();
        for i in 0..c.len() {
            assert_eq!(raw.iii[i], raw_stream[i]);
            assert_eq!(pct.ii_pct[i], pct_stream[i]);
        }
    }
}
