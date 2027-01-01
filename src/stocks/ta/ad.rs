//! # Accumulation/Distribution (A/D)
//!
//! Close location value times volume, accumulated:
//!
//! ```text
//! CLV = ((close − low) − (high − close)) / (high − low)     // 0 if high == low
//! A/D += CLV × volume
//! ```
//!
//! First bar seeds A/D with that bar's money-flow volume. Absolute level is arbitrary;
//! slope and divergence vs price are the usual reads.
//!
//! ```
//! use finance_solution::stocks::ta::{ad, AdParams};
//! let h = [10.0, 12.0];
//! let l = [8.0, 10.0];
//! let c = [10.0, 12.0]; // close at high → CLV = 1
//! let v = [100.0, 50.0];
//! let s = ad(&h, &l, &c, &v, AdParams::default_pack()).unwrap();
//! assert!((s.ad[0].unwrap() - 100.0).abs() < 1e-12);
//! assert!((s.ad[1].unwrap() - 150.0).abs() < 1e-12);
//! ```

use crate::stocks::ta::common::{
    opt_cell, require_hlc, require_same_len, validate_positive_volume,
};
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::{columns_with_strings, print_table_locale_opt};

/// A/D has no lookback; pack is a unit for API consistency.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct AdParams;

impl AdParams {
    pub const fn default_pack() -> Self {
        Self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedAd {
    params: AdParams,
}

impl ValidatedAd {
    pub fn new(params: AdParams) -> FinanceResult<Self> {
        Ok(Self { params })
    }

    pub fn params(self) -> AdParams {
        self.params
    }

    pub fn compute(
        self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<AdSeries> {
        ad_validated(high, low, close, volume, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdSeries {
    pub ad: Vec<Option<f64>>,
    pub params: AdParams,
}

impl AdSeries {
    pub fn last(&self) -> Option<f64> {
        self.ad.iter().rev().find_map(|x| *x)
    }
}

/// Close-location money-flow multiplier in `[-1, 1]`. Flat bars contribute 0.
pub(crate) fn close_location_value(high: f64, low: f64, close: f64) -> f64 {
    let range = high - low;
    if range == 0.0 {
        0.0
    } else {
        ((close - low) - (high - close)) / range
    }
}

/// Incremental A/D. Each [`push`](Self::push) is O(1).
#[derive(Clone, Debug)]
pub struct AdState {
    params: AdParams,
    ad: f64,
    started: bool,
    last: Option<f64>,
}

impl AdState {
    pub fn new(params: AdParams) -> FinanceResult<Self> {
        let _ = ValidatedAd::new(params)?;
        Ok(Self {
            params,
            ad: 0.0,
            started: false,
            last: None,
        })
    }

    pub fn from_history(
        params: AdParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close, volume)?;
        Ok(s)
    }

    pub fn params(&self) -> AdParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.ad = 0.0;
        self.started = false;
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64, close: f64, volume: f64) -> FinanceResult<f64> {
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
        let mfv = close_location_value(high, low, close) * volume;
        if self.started {
            self.ad += mfv;
        } else {
            self.ad = mfv;
            self.started = true;
        }
        self.last = Some(self.ad);
        Ok(self.ad)
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Vec<f64>> {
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

pub fn ad(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: AdParams,
) -> FinanceResult<AdSeries> {
    ValidatedAd::new(params)?.compute(high, low, close, volume)
}

fn ad_validated(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    eng: ValidatedAd,
) -> FinanceResult<AdSeries> {
    let mut st = AdState::new(eng.params)?;
    let raw = st.push_bars(high, low, close, volume)?;
    Ok(AdSeries {
        ad: raw.into_iter().map(Some).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct AdSolution {
    series: AdSeries,
    close: Vec<f64>,
    volume: Vec<f64>,
    formula: String,
}

impl AdSolution {
    pub fn series(&self) -> &AdSeries {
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
            ("ad", "f", true),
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
                    opt_cell(self.series.ad[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{ad_solution, AdParams};
/// let h = [11.0, 12.0, 11.5];
/// let l = [9.0, 10.0, 10.0];
/// let c = [10.0, 11.0, 10.5];
/// let v = [100.0, 80.0, 40.0];
/// let sol = ad_solution(&h, &l, &c, &v, AdParams::default_pack()).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn ad_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: AdParams,
) -> FinanceResult<AdSolution> {
    let series = ad(high, low, close, volume, params)?;
    Ok(AdSolution {
        series,
        close: close.to_vec(),
        volume: volume.to_vec(),
        formula: "A/D += CLV × volume; CLV = ((C−L)−(H−C))/(H−L), 0 if H=L".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_at_high_adds_full_volume() {
        let h = [10.0, 12.0];
        let l = [8.0, 10.0];
        let c = [10.0, 12.0];
        let v = [100.0, 50.0];
        let s = ad(&h, &l, &c, &v, AdParams::default_pack()).unwrap();
        assert!((s.ad[0].unwrap() - 100.0).abs() < 1e-12);
        assert!((s.ad[1].unwrap() - 150.0).abs() < 1e-12);
    }

    #[test]
    fn flat_bar_adds_zero() {
        let h = [10.0, 10.0];
        let l = [10.0, 10.0];
        let c = [10.0, 10.0];
        let v = [100.0, 50.0];
        let s = ad(&h, &l, &c, &v, AdParams::default_pack()).unwrap();
        assert!((s.ad[0].unwrap() - 0.0).abs() < 1e-12);
        assert!((s.ad[1].unwrap() - 0.0).abs() < 1e-12);
    }

    #[test]
    fn close_at_low_subtracts_volume() {
        let h = [10.0];
        let l = [8.0];
        let c = [8.0];
        let v = [40.0];
        let s = ad(&h, &l, &c, &v, AdParams::default_pack()).unwrap();
        assert!((s.ad[0].unwrap() + 40.0).abs() < 1e-12);
    }

    #[test]
    fn state_parity() {
        let h = [11.0, 12.0, 11.5, 13.0];
        let l = [9.0, 10.0, 10.0, 11.0];
        let c = [10.0, 11.5, 10.5, 12.0];
        let v = [100.0, 80.0, 40.0, 70.0];
        let batch = ad(&h, &l, &c, &v, AdParams::default_pack()).unwrap();
        let mut st = AdState::new(AdParams::default_pack()).unwrap();
        let streamed = st.push_bars(&h, &l, &c, &v).unwrap();
        for i in 0..h.len() {
            assert!((batch.ad[i].unwrap() - streamed[i]).abs() < 1e-12);
        }
    }

    #[test]
    fn negative_volume_err() {
        let h = [10.0];
        let l = [9.0];
        let c = [9.5];
        let v = [-1.0];
        assert!(ad(&h, &l, &c, &v, AdParams::default_pack()).is_err());
    }
}
