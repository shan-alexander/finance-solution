//! # True Strength Index (TSI)
//!
//! Double-smoothed momentum oscillator (Blau):
//!
//! ```text
//! pc      = close − prior close
//! TSI     = 100 * EMA(EMA(pc, long), short) / EMA(EMA(|pc|, long), short)
//! Signal  = EMA(TSI, signal)
//! ```
//!
//! Default **25 / 13**, signal **13**. First price change is on bar 1.
//! When the smoothed absolute momentum is 0, TSI is **0**.
//!
//! ```
//! use finance_solution::stocks::ta::{tsi, TsiParams};
//! let c: Vec<f64> = (0..80).map(|i| 100.0 + i as f64 * 0.25).collect();
//! let s = tsi(&c, TsiParams::standard()).unwrap();
//! assert!(s.tsi.iter().rev().find_map(|x| *x).unwrap() > 0.0);
//! ```

use crate::stocks::ta::common::{opt_cell, push_ema_opt, validate_series};
use crate::stocks::ta::moving_average::EmaState;
use crate::util::error::FinanceResult;
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// TSI parameter pack: first EMA `long`, second EMA `short`, signal EMA.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TsiParams {
    pub long: usize,
    pub short: usize,
    pub signal: usize,
}

impl TsiParams {
    pub const fn new(long: usize, short: usize, signal: usize) -> Self {
        Self {
            long,
            short,
            signal,
        }
    }

    /// Classic Blau `(25, 13)` with signal 13.
    pub const fn standard() -> Self {
        Self::new(25, 13, 13)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedTsi {
    params: TsiParams,
}

impl ValidatedTsi {
    pub fn new(params: TsiParams) -> FinanceResult<Self> {
        PeriodLength::new(params.long)?;
        PeriodLength::new(params.short)?;
        PeriodLength::new(params.signal)?;
        Ok(Self { params })
    }

    pub fn params(self) -> TsiParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<TsiSeries> {
        tsi_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TsiSeries {
    pub tsi: Vec<Option<f64>>,
    pub signal: Vec<Option<f64>>,
    pub params: TsiParams,
}

impl TsiSeries {
    pub fn last(&self) -> Option<(f64, f64)> {
        let t = self.tsi.iter().rev().find_map(|x| *x)?;
        let s = self.signal.iter().rev().find_map(|x| *x)?;
        Some((t, s))
    }
}

/// One-bar TSI output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TsiBar {
    pub tsi: Option<f64>,
    pub signal: Option<f64>,
}

/// Incremental TSI.
#[derive(Clone, Debug)]
pub struct TsiState {
    params: TsiParams,
    prev_close: Option<f64>,
    pc_long: EmaState,
    abs_long: EmaState,
    pc_short: EmaState,
    abs_short: EmaState,
    signal: EmaState,
    last: Option<TsiBar>,
}

impl TsiState {
    pub fn new(params: TsiParams) -> FinanceResult<Self> {
        let _ = ValidatedTsi::new(params)?;
        Ok(Self {
            params,
            prev_close: None,
            pc_long: EmaState::new(params.long)?,
            abs_long: EmaState::new(params.long)?,
            pc_short: EmaState::new(params.short)?,
            abs_short: EmaState::new(params.short)?,
            signal: EmaState::new(params.signal)?,
            last: None,
        })
    }

    pub fn from_history(params: TsiParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> TsiParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev_close = None;
        self.pc_long.reset();
        self.abs_long.reset();
        self.pc_short.reset();
        self.abs_short.reset();
        self.signal.reset();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<TsiBar> {
        crate::util::error::require_finite("close", close)?;
        let bar = if let Some(prev) = self.prev_close {
            let pc = close - prev;
            let num1 = self.pc_long.push(pc)?;
            let den1 = self.abs_long.push(pc.abs())?;
            let num = push_ema_opt(&mut self.pc_short, num1)?;
            let den = push_ema_opt(&mut self.abs_short, den1)?;
            let tsi = match (num, den) {
                (Some(n), Some(d)) => Some(if d == 0.0 { 0.0 } else { 100.0 * n / d }),
                _ => None,
            };
            let signal = push_ema_opt(&mut self.signal, tsi)?;
            TsiBar { tsi, signal }
        } else {
            TsiBar {
                tsi: None,
                signal: None,
            }
        };
        self.prev_close = Some(close);
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<TsiBar>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<TsiBar> {
        self.last
    }
}

pub fn tsi(closes: &[f64], params: TsiParams) -> FinanceResult<TsiSeries> {
    ValidatedTsi::new(params)?.compute(closes)
}

fn tsi_validated(closes: &[f64], eng: ValidatedTsi) -> FinanceResult<TsiSeries> {
    let mut st = TsiState::new(eng.params)?;
    let bars = st.push_bars(closes)?;
    Ok(TsiSeries {
        tsi: bars.iter().map(|b| b.tsi).collect(),
        signal: bars.iter().map(|b| b.signal).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct TsiSolution {
    series: TsiSeries,
    closes: Vec<f64>,
    formula: String,
}

impl TsiSolution {
    pub fn series(&self) -> &TsiSeries {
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
            ("tsi", "f", true),
            ("signal", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.tsi[i]),
                    opt_cell(self.series.signal[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{tsi_solution, TsiParams};
/// let c: Vec<f64> = (0..90).map(|i| 100.0 + i as f64 * 0.1).collect();
/// let sol = tsi_solution(&c, TsiParams::standard()).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn tsi_solution(closes: &[f64], params: TsiParams) -> FinanceResult<TsiSolution> {
    let series = tsi(closes, params)?;
    Ok(TsiSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "TSI: 100 * EMA(EMA(pc, {}), {}) / EMA(EMA(|pc|, {}), {}); signal = EMA(TSI, {})",
            params.long, params.short, params.long, params.short, params.signal
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rising_path_positive() {
        let c: Vec<f64> = (0..90).map(|i| 100.0 + i as f64).collect();
        let s = tsi(&c, TsiParams::standard()).unwrap();
        assert!(s.tsi.iter().rev().find_map(|x| *x).unwrap() > 50.0);
        assert!(s.last().is_some());
    }

    #[test]
    fn flat_is_zero() {
        let c = vec![100.0; 90];
        let s = tsi(&c, TsiParams::new(5, 3, 3)).unwrap();
        let last = s.tsi.iter().rev().find_map(|x| *x).unwrap();
        assert!(last.abs() < 1e-12);
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..70)
            .map(|i| 80.0 + (i as f64 * 0.3).sin() * 5.0)
            .collect();
        let p = TsiParams::new(8, 4, 4);
        let batch = tsi(&c, p).unwrap();
        let mut st = TsiState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.tsi[i], streamed[i].tsi);
            assert_eq!(batch.signal[i], streamed[i].signal);
        }
    }
}
