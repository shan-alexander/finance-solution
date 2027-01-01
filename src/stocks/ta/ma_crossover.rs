//! # Moving-average crossover helper
//!
//! Compose a fast and slow MA of the same kind (SMA or EMA):
//!
//! ```text
//! spread = fast − slow
//! cross  = bullish when prior spread ≤ 0 and spread > 0
//!          bearish when prior spread ≥ 0 and spread < 0
//! ```
//!
//! Default **SMA 10 / 30**. `fast` must be `< slow`.
//!
//! ```
//! use finance_solution::stocks::ta::{ma_crossover, MaCrossParams};
//! let c: Vec<f64> = (1..=40).map(|x| x as f64).collect();
//! let s = ma_crossover(&c, MaCrossParams::standard()).unwrap();
//! assert!(s.spread.iter().any(|x| x.is_some()));
//! ```

use crate::stocks::ta::common::{opt_cell, validate_series};
use crate::stocks::ta::moving_average::{EmaState, SmaState};
use crate::util::error::{FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// MA kind used for both legs of the crossover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MaKind {
    #[default]
    Sma,
    Ema,
}

/// Detected crossover on this bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaCross {
    Bullish,
    Bearish,
}

/// Crossover parameter pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaCrossParams {
    pub fast: usize,
    pub slow: usize,
    pub kind: MaKind,
}

impl MaCrossParams {
    pub const fn new(fast: usize, slow: usize, kind: MaKind) -> Self {
        Self { fast, slow, kind }
    }

    /// SMA 10 / 30.
    pub const fn standard() -> Self {
        Self::new(10, 30, MaKind::Sma)
    }

    pub const fn ema(fast: usize, slow: usize) -> Self {
        Self::new(fast, slow, MaKind::Ema)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedMaCross {
    params: MaCrossParams,
}

impl ValidatedMaCross {
    pub fn new(params: MaCrossParams) -> FinanceResult<Self> {
        PeriodLength::new(params.fast)?;
        PeriodLength::new(params.slow)?;
        if params.fast >= params.slow {
            return Err(FinanceError::Unsolvable {
                message: "MA crossover requires fast period < slow period",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> MaCrossParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<MaCrossSeries> {
        ma_crossover_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaCrossSeries {
    pub fast: Vec<Option<f64>>,
    pub slow: Vec<Option<f64>>,
    pub spread: Vec<Option<f64>>,
    pub cross: Vec<Option<MaCross>>,
    pub params: MaCrossParams,
}

/// One-bar crossover output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaCrossBar {
    pub fast: Option<f64>,
    pub slow: Option<f64>,
    pub spread: Option<f64>,
    pub cross: Option<MaCross>,
}

#[derive(Clone, Debug)]
enum MaLeg {
    Sma(SmaState),
    Ema(EmaState),
}

impl MaLeg {
    fn new(kind: MaKind, period: usize) -> FinanceResult<Self> {
        Ok(match kind {
            MaKind::Sma => MaLeg::Sma(SmaState::new(period)?),
            MaKind::Ema => MaLeg::Ema(EmaState::new(period)?),
        })
    }

    fn push(&mut self, close: f64) -> FinanceResult<Option<f64>> {
        match self {
            MaLeg::Sma(s) => s.push(close),
            MaLeg::Ema(s) => s.push(close),
        }
    }

    fn reset(&mut self) {
        match self {
            MaLeg::Sma(s) => s.reset(),
            MaLeg::Ema(s) => s.reset(),
        }
    }
}

/// Incremental MA crossover.
#[derive(Clone, Debug)]
pub struct MaCrossState {
    params: MaCrossParams,
    fast: MaLeg,
    slow: MaLeg,
    prev_spread: Option<f64>,
    last: Option<MaCrossBar>,
}

impl MaCrossState {
    pub fn new(params: MaCrossParams) -> FinanceResult<Self> {
        let _ = ValidatedMaCross::new(params)?;
        Ok(Self {
            params,
            fast: MaLeg::new(params.kind, params.fast)?,
            slow: MaLeg::new(params.kind, params.slow)?,
            prev_spread: None,
            last: None,
        })
    }

    pub fn from_history(params: MaCrossParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> MaCrossParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.fast.reset();
        self.slow.reset();
        self.prev_spread = None;
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<MaCrossBar> {
        let fast = self.fast.push(close)?;
        let slow = self.slow.push(close)?;
        let spread = match (fast, slow) {
            (Some(f), Some(s)) => Some(f - s),
            _ => None,
        };
        let cross = match (self.prev_spread, spread) {
            (Some(prev), Some(cur)) if prev <= 0.0 && cur > 0.0 => Some(MaCross::Bullish),
            (Some(prev), Some(cur)) if prev >= 0.0 && cur < 0.0 => Some(MaCross::Bearish),
            _ => None,
        };
        if spread.is_some() {
            self.prev_spread = spread;
        }
        let bar = MaCrossBar {
            fast,
            slow,
            spread,
            cross,
        };
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<MaCrossBar>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<MaCrossBar> {
        self.last
    }
}

pub fn ma_crossover(closes: &[f64], params: MaCrossParams) -> FinanceResult<MaCrossSeries> {
    ValidatedMaCross::new(params)?.compute(closes)
}

fn ma_crossover_validated(closes: &[f64], eng: ValidatedMaCross) -> FinanceResult<MaCrossSeries> {
    let mut st = MaCrossState::new(eng.params)?;
    let bars = st.push_bars(closes)?;
    Ok(MaCrossSeries {
        fast: bars.iter().map(|b| b.fast).collect(),
        slow: bars.iter().map(|b| b.slow).collect(),
        spread: bars.iter().map(|b| b.spread).collect(),
        cross: bars.iter().map(|b| b.cross).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct MaCrossSolution {
    series: MaCrossSeries,
    closes: Vec<f64>,
    formula: String,
}

impl MaCrossSolution {
    pub fn series(&self) -> &MaCrossSeries {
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
            ("fast", "f", true),
            ("slow", "f", true),
            ("spread", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.fast[i]),
                    opt_cell(self.series.slow[i]),
                    opt_cell(self.series.spread[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{ma_crossover_solution, MaCrossParams};
/// let c: Vec<f64> = (1..=40).map(|x| 10.0 + x as f64).collect();
/// let sol = ma_crossover_solution(&c, MaCrossParams::standard()).unwrap();
/// assert!(sol.formula().contains("10"));
/// ```
pub fn ma_crossover_solution(
    closes: &[f64],
    params: MaCrossParams,
) -> FinanceResult<MaCrossSolution> {
    let series = ma_crossover(closes, params)?;
    let kind = match params.kind {
        MaKind::Sma => "SMA",
        MaKind::Ema => "EMA",
    };
    Ok(MaCrossSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "MA crossover: {kind}({}) vs {kind}({}); spread = fast − slow",
            params.fast, params.slow
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rising_fast_above_slow() {
        let c: Vec<f64> = (1..=40).map(|x| x as f64).collect();
        let s = ma_crossover(&c, MaCrossParams::new(3, 8, MaKind::Sma)).unwrap();
        let last = s.spread.iter().rev().find_map(|x| *x).unwrap();
        assert!(last > 0.0);
    }

    #[test]
    fn detects_bullish_cross() {
        // Fall then rise so fast SMA crosses above slow SMA.
        let mut c: Vec<f64> = (0..15).map(|i| 30.0 - i as f64).collect();
        c.extend((0..20).map(|i| 16.0 + i as f64));
        let s = ma_crossover(&c, MaCrossParams::new(3, 8, MaKind::Sma)).unwrap();
        assert!(s.cross.contains(&Some(MaCross::Bullish)));
    }

    #[test]
    fn fast_not_lt_slow_err() {
        assert!(MaCrossState::new(MaCrossParams::new(30, 10, MaKind::Sma)).is_err());
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..40)
            .map(|i| 25.0 + (i as f64 * 0.4).sin() * 3.0)
            .collect();
        let p = MaCrossParams::ema(4, 9);
        let batch = ma_crossover(&c, p).unwrap();
        let mut st = MaCrossState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.spread[i], streamed[i].spread);
            assert_eq!(batch.cross[i], streamed[i].cross);
        }
    }
}
