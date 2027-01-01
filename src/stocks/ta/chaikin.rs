//! # Chaikin Oscillator
//!
//! MACD-style oscillator on the Accumulation/Distribution line:
//!
//! ```text
//! Chaikin = EMA(A/D, fast) − EMA(A/D, slow)
//! ```
//!
//! Default **3 / 10**. Warm-up follows the slow EMA of A/D (A/D is defined from bar 0).
//!
//! ```
//! use finance_solution::stocks::ta::{chaikin_oscillator, ChaikinOscParams};
//! let h: Vec<f64> = (1..=20).map(|x| 10.0 + x as f64).collect();
//! let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
//! let c: Vec<f64> = h.iter().map(|x| x - 0.25).collect();
//! let v = vec![100.0; 20];
//! let s = chaikin_oscillator(&h, &l, &c, &v, ChaikinOscParams::standard()).unwrap();
//! assert!(s.osc[8].is_none());
//! assert!(s.osc[9].is_some());
//! ```

use crate::stocks::ta::ad::{AdParams, AdState};
use crate::stocks::ta::common::{
    opt_cell, require_hlc, require_same_len, validate_positive_volume,
};
use crate::stocks::ta::moving_average::EmaState;
use crate::util::error::{FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChaikinOscParams {
    pub fast: usize,
    pub slow: usize,
}

impl ChaikinOscParams {
    pub const fn new(fast: usize, slow: usize) -> Self {
        Self { fast, slow }
    }

    /// Classic Chaikin Oscillator `(3, 10)`.
    pub const fn standard() -> Self {
        Self { fast: 3, slow: 10 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedChaikinOsc {
    params: ChaikinOscParams,
}

impl ValidatedChaikinOsc {
    pub fn new(params: ChaikinOscParams) -> FinanceResult<Self> {
        PeriodLength::new(params.fast)?;
        PeriodLength::new(params.slow)?;
        if params.fast >= params.slow {
            return Err(FinanceError::Unsolvable {
                message: "Chaikin requires fast period < slow period",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> ChaikinOscParams {
        self.params
    }

    pub fn compute(
        self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<ChaikinOscSeries> {
        chaikin_validated(high, low, close, volume, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChaikinOscSeries {
    pub osc: Vec<Option<f64>>,
    pub params: ChaikinOscParams,
}

impl ChaikinOscSeries {
    pub fn last(&self) -> Option<f64> {
        self.osc.iter().rev().find_map(|x| *x)
    }
}

/// Incremental Chaikin Oscillator.
#[derive(Clone, Debug)]
pub struct ChaikinOscState {
    params: ChaikinOscParams,
    ad: AdState,
    fast: EmaState,
    slow: EmaState,
    last: Option<f64>,
}

impl ChaikinOscState {
    pub fn new(params: ChaikinOscParams) -> FinanceResult<Self> {
        let _ = ValidatedChaikinOsc::new(params)?;
        Ok(Self {
            params,
            ad: AdState::new(AdParams::default_pack())?,
            fast: EmaState::new(params.fast)?,
            slow: EmaState::new(params.slow)?,
            last: None,
        })
    }

    pub fn from_history(
        params: ChaikinOscParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
        volume: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close, volume)?;
        Ok(s)
    }

    pub fn params(&self) -> ChaikinOscParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.ad.reset();
        self.fast.reset();
        self.slow.reset();
        self.last = None;
    }

    pub fn push(
        &mut self,
        high: f64,
        low: f64,
        close: f64,
        volume: f64,
    ) -> FinanceResult<Option<f64>> {
        let ad = self.ad.push(high, low, close, volume)?;
        let f = self.fast.push(ad)?;
        let s = self.slow.push(ad)?;
        let val = match (f, s) {
            (Some(fv), Some(sv)) => Some(fv - sv),
            _ => None,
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

pub fn chaikin_oscillator(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: ChaikinOscParams,
) -> FinanceResult<ChaikinOscSeries> {
    ValidatedChaikinOsc::new(params)?.compute(high, low, close, volume)
}

fn chaikin_validated(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    eng: ValidatedChaikinOsc,
) -> FinanceResult<ChaikinOscSeries> {
    let mut st = ChaikinOscState::new(eng.params)?;
    let osc = st.push_bars(high, low, close, volume)?;
    Ok(ChaikinOscSeries {
        osc,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct ChaikinOscSolution {
    series: ChaikinOscSeries,
    close: Vec<f64>,
    formula: String,
}

impl ChaikinOscSolution {
    pub fn series(&self) -> &ChaikinOscSeries {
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
            ("chaikin", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| vec![i.to_string(), c.to_string(), opt_cell(self.series.osc[i])])
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{chaikin_oscillator_solution, ChaikinOscParams};
/// let h: Vec<f64> = (1..=16).map(|x| 10.0 + x as f64).collect();
/// let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
/// let c: Vec<f64> = h.iter().map(|x| x - 0.4).collect();
/// let v = vec![50.0; 16];
/// let sol = chaikin_oscillator_solution(&h, &l, &c, &v, ChaikinOscParams::standard()).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn chaikin_oscillator_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    volume: &[f64],
    params: ChaikinOscParams,
) -> FinanceResult<ChaikinOscSolution> {
    let series = chaikin_oscillator(high, low, close, volume, params)?;
    Ok(ChaikinOscSolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "Chaikin({},{}): EMA(A/D, fast) − EMA(A/D, slow)",
            params.fast, params.slow
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(n: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
        let h: Vec<f64> = (1..=n).map(|x| 10.0 + x as f64).collect();
        let l: Vec<f64> = h.iter().map(|x| x - 1.0).collect();
        let c: Vec<f64> = h.iter().map(|x| x - 0.25).collect();
        let v = vec![100.0; n];
        (h, l, c, v)
    }

    #[test]
    fn slow_ema_warmup() {
        let (h, l, c, v) = sample(12);
        let s = chaikin_oscillator(&h, &l, &c, &v, ChaikinOscParams::standard()).unwrap();
        assert!(s.osc[8].is_none());
        assert!(s.osc[9].is_some());
    }

    #[test]
    fn fast_not_lt_slow_err() {
        assert!(ChaikinOscState::new(ChaikinOscParams::new(10, 3)).is_err());
        assert!(ChaikinOscState::new(ChaikinOscParams::new(10, 10)).is_err());
    }

    #[test]
    fn state_parity() {
        let (h, l, c, v) = sample(24);
        let p = ChaikinOscParams::standard();
        let batch = chaikin_oscillator(&h, &l, &c, &v, p).unwrap();
        let mut st = ChaikinOscState::new(p).unwrap();
        let streamed = st.push_bars(&h, &l, &c, &v).unwrap();
        for i in 0..h.len() {
            assert_eq!(batch.osc[i], streamed[i]);
        }
    }
}
