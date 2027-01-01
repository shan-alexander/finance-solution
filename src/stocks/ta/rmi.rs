//! # Relative Momentum Index (RMI)
//!
//! RSI using momentum over `momentum` bars instead of a 1-bar change:
//!
//! ```text
//! mom[i]   = close[i] − close[i − momentum]
//! avg_gain / avg_loss: Wilder smooth of mom over `period`
//! RMI      = 100 − 100 / (1 + avg_gain / avg_loss)
//! ```
//!
//! Default **period 20**, **momentum 5**. First RMI at index `momentum + period − 1`.
//! Flat averages (`avg_gain = avg_loss = 0`) → **50**; no losses → **100**.
//!
//! ```
//! use finance_solution::stocks::ta::{rmi, RmiParams};
//! let c: Vec<f64> = (0..40).map(|i| 100.0 + i as f64).collect();
//! let s = rmi(&c, RmiParams::standard()).unwrap();
//! assert!(s.rmi[23].is_none());
//! assert!(s.rmi[24].is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, validate_series};
use crate::stocks::ta::ring::RingF64;
use crate::util::error::{require_finite, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// RMI lookback pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RmiParams {
    pub period: usize,
    pub momentum: usize,
}

impl RmiParams {
    pub const fn new(period: usize, momentum: usize) -> Self {
        Self { period, momentum }
    }

    /// Common `(20, 5)`.
    pub const fn standard() -> Self {
        Self::new(20, 5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedRmi {
    params: RmiParams,
}

impl ValidatedRmi {
    pub fn new(params: RmiParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        PeriodLength::new(params.momentum)?;
        Ok(Self { params })
    }

    pub fn params(self) -> RmiParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<RmiSeries> {
        rmi_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RmiSeries {
    pub rmi: Vec<Option<f64>>,
    pub params: RmiParams,
}

impl RmiSeries {
    pub fn last(&self) -> Option<f64> {
        self.rmi.iter().rev().find_map(|x| *x)
    }
}

/// Incremental RMI.
#[derive(Clone, Debug)]
pub struct RmiState {
    params: RmiParams,
    lag: RingF64,
    avg_gain: Option<f64>,
    avg_loss: Option<f64>,
    seed_gains: Vec<f64>,
    seed_losses: Vec<f64>,
    last: Option<f64>,
}

impl RmiState {
    pub fn new(params: RmiParams) -> FinanceResult<Self> {
        let _ = ValidatedRmi::new(params)?;
        Ok(Self {
            params,
            lag: RingF64::with_capacity(params.momentum),
            avg_gain: None,
            avg_loss: None,
            seed_gains: Vec::with_capacity(params.period),
            seed_losses: Vec::with_capacity(params.period),
            last: None,
        })
    }

    pub fn from_history(params: RmiParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> RmiParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.lag.clear();
        self.avg_gain = None;
        self.avg_loss = None;
        self.seed_gains.clear();
        self.seed_losses.clear();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        require_finite("close", close)?;
        let out = if self.lag.is_full() {
            let prev = self.lag.oldest().unwrap();
            let ch = close - prev;
            let gain = ch.max(0.0);
            let loss = (-ch).max(0.0);
            let period = self.params.period;
            if self.avg_gain.is_none() {
                self.seed_gains.push(gain);
                self.seed_losses.push(loss);
                if self.seed_gains.len() == period {
                    let ag = self.seed_gains.iter().sum::<f64>() / period as f64;
                    let al = self.seed_losses.iter().sum::<f64>() / period as f64;
                    self.avg_gain = Some(ag);
                    self.avg_loss = Some(al);
                    self.last = Some(rmi_from_avgs(ag, al));
                    self.last
                } else {
                    None
                }
            } else {
                let ag = self.avg_gain.unwrap();
                let al = self.avg_loss.unwrap();
                let ag = (ag * (period as f64 - 1.0) + gain) / period as f64;
                let al = (al * (period as f64 - 1.0) + loss) / period as f64;
                self.avg_gain = Some(ag);
                self.avg_loss = Some(al);
                self.last = Some(rmi_from_avgs(ag, al));
                self.last
            }
        } else {
            None
        };
        let _ = self.lag.push(close);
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

fn rmi_from_avgs(avg_gain: f64, avg_loss: f64) -> f64 {
    if avg_loss == 0.0 {
        return if avg_gain == 0.0 { 50.0 } else { 100.0 };
    }
    let rs = avg_gain / avg_loss;
    100.0 - 100.0 / (1.0 + rs)
}

pub fn rmi(closes: &[f64], params: RmiParams) -> FinanceResult<RmiSeries> {
    ValidatedRmi::new(params)?.compute(closes)
}

fn rmi_validated(closes: &[f64], eng: ValidatedRmi) -> FinanceResult<RmiSeries> {
    let mut st = RmiState::new(eng.params)?;
    let rmi = st.push_bars(closes)?;
    Ok(RmiSeries {
        rmi,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct RmiSolution {
    series: RmiSeries,
    closes: Vec<f64>,
    formula: String,
}

impl RmiSolution {
    pub fn series(&self) -> &RmiSeries {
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
            ("rmi", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.rmi[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{rmi_solution, RmiParams};
/// let c: Vec<f64> = (0..40).map(|i| 100.0 + i as f64 * 0.4).collect();
/// let sol = rmi_solution(&c, RmiParams::standard()).unwrap();
/// assert!(sol.series().last().unwrap() > 50.0);
/// ```
pub fn rmi_solution(closes: &[f64], params: RmiParams) -> FinanceResult<RmiSolution> {
    let series = rmi(closes, params)?;
    Ok(RmiSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "RMI(period={}, momentum={}): Wilder RSI of {}-bar momentum",
            params.period, params.momentum, params.momentum
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::ta::{rsi, RsiParams};

    #[test]
    fn momentum_1_matches_rsi() {
        let c: Vec<f64> = (0..40)
            .map(|i| 100.0 + (i as f64 * 0.3).sin() * 4.0)
            .collect();
        let r = rsi(&c, RsiParams::period_14()).unwrap();
        let m = rmi(&c, RmiParams::new(14, 1)).unwrap();
        assert_eq!(r.rsi, m.rmi);
    }

    #[test]
    fn warmup_index() {
        let c: Vec<f64> = (0..40).map(|i| 100.0 + i as f64).collect();
        let s = rmi(&c, RmiParams::standard()).unwrap();
        assert!(s.rmi[23].is_none());
        assert!(s.rmi[24].is_some());
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..50)
            .map(|i| 30.0 + (i as f64 * 0.2).cos() * 3.0)
            .collect();
        let p = RmiParams::new(8, 3);
        let batch = rmi(&c, p).unwrap();
        let mut st = RmiState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        assert_eq!(batch.rmi, streamed);
    }
}
