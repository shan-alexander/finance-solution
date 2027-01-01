//! # Percentage Price Oscillator (PPO) and Absolute Price Oscillator (APO)
//!
//! ```text
//! APO    = EMA(fast) − EMA(slow)
//! PPO    = 100 * APO / EMA(slow)
//! Signal = EMA(line, signal)
//! Hist   = line − Signal
//! ```
//!
//! Default **12 / 26 / 9**. `fast` must be `< slow`. PPO is `None` when the slow EMA is 0.
//!
//! ```
//! use finance_solution::stocks::ta::{ppo, PpoParams};
//! let c: Vec<f64> = (1..=60).map(|x| 100.0 + x as f64 * 0.2).collect();
//! let s = ppo(&c, PpoParams::standard()).unwrap();
//! assert!(s.last().is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, push_ema_opt, validate_series};
use crate::stocks::ta::moving_average::EmaState;
use crate::util::error::{FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// PPO / APO parameter pack: `fast < slow`, all periods ≥ 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PpoParams {
    pub fast: usize,
    pub slow: usize,
    pub signal: usize,
}

impl PpoParams {
    pub const fn new(fast: usize, slow: usize, signal: usize) -> Self {
        Self { fast, slow, signal }
    }

    /// Classic `(12, 26, 9)`.
    pub const fn standard() -> Self {
        Self::new(12, 26, 9)
    }
}

/// APO uses the same periods as PPO.
pub type ApoParams = PpoParams;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedPpo {
    params: PpoParams,
}

impl ValidatedPpo {
    pub fn new(params: PpoParams) -> FinanceResult<Self> {
        PeriodLength::new(params.fast)?;
        PeriodLength::new(params.slow)?;
        PeriodLength::new(params.signal)?;
        if params.fast >= params.slow {
            return Err(FinanceError::Unsolvable {
                message: "PPO/APO requires fast period < slow period",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> PpoParams {
        self.params
    }

    pub fn compute_ppo(self, closes: &[f64]) -> FinanceResult<PpoSeries> {
        ppo_validated(closes, self)
    }

    pub fn compute_apo(self, closes: &[f64]) -> FinanceResult<ApoSeries> {
        apo_validated(closes, self)
    }
}

pub type ValidatedApo = ValidatedPpo;

#[derive(Clone, Debug, PartialEq)]
pub struct PpoSeries {
    pub ppo: Vec<Option<f64>>,
    pub signal: Vec<Option<f64>>,
    pub histogram: Vec<Option<f64>>,
    pub params: PpoParams,
}

impl PpoSeries {
    pub fn last(&self) -> Option<(f64, f64, f64)> {
        last_triple(&self.ppo, &self.signal, &self.histogram)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApoSeries {
    pub apo: Vec<Option<f64>>,
    pub signal: Vec<Option<f64>>,
    pub histogram: Vec<Option<f64>>,
    pub params: ApoParams,
}

impl ApoSeries {
    pub fn last(&self) -> Option<(f64, f64, f64)> {
        last_triple(&self.apo, &self.signal, &self.histogram)
    }
}

fn last_triple(
    line: &[Option<f64>],
    signal: &[Option<f64>],
    hist: &[Option<f64>],
) -> Option<(f64, f64, f64)> {
    let m = line.iter().rev().find_map(|x| *x)?;
    let s = signal.iter().rev().find_map(|x| *x)?;
    let h = hist.iter().rev().find_map(|x| *x)?;
    Some((m, s, h))
}

/// One-bar PPO / APO output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OscBar {
    pub line: Option<f64>,
    pub signal: Option<f64>,
    pub histogram: Option<f64>,
}

/// Incremental APO (EMA fast − EMA slow) with signal / histogram.
#[derive(Clone, Debug)]
pub struct ApoState {
    params: ApoParams,
    fast: EmaState,
    slow: EmaState,
    signal: EmaState,
    last: Option<OscBar>,
}

impl ApoState {
    pub fn new(params: ApoParams) -> FinanceResult<Self> {
        let _ = ValidatedPpo::new(params)?;
        Ok(Self {
            params,
            fast: EmaState::new(params.fast)?,
            slow: EmaState::new(params.slow)?,
            signal: EmaState::new(params.signal)?,
            last: None,
        })
    }

    pub fn from_history(params: ApoParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> ApoParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.fast.reset();
        self.slow.reset();
        self.signal.reset();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<OscBar> {
        let f = self.fast.push(close)?;
        let s = self.slow.push(close)?;
        let line = match (f, s) {
            (Some(fv), Some(sv)) => Some(fv - sv),
            _ => None,
        };
        let signal = push_ema_opt(&mut self.signal, line)?;
        let histogram = match (line, signal) {
            (Some(l), Some(sig)) => Some(l - sig),
            _ => None,
        };
        let bar = OscBar {
            line,
            signal,
            histogram,
        };
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<OscBar>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<OscBar> {
        self.last
    }
}

/// Incremental PPO (`100 * APO / EMA(slow)`).
#[derive(Clone, Debug)]
pub struct PpoState {
    params: PpoParams,
    fast: EmaState,
    slow: EmaState,
    signal: EmaState,
    last: Option<OscBar>,
}

impl PpoState {
    pub fn new(params: PpoParams) -> FinanceResult<Self> {
        let _ = ValidatedPpo::new(params)?;
        Ok(Self {
            params,
            fast: EmaState::new(params.fast)?,
            slow: EmaState::new(params.slow)?,
            signal: EmaState::new(params.signal)?,
            last: None,
        })
    }

    pub fn from_history(params: PpoParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> PpoParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.fast.reset();
        self.slow.reset();
        self.signal.reset();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<OscBar> {
        let f = self.fast.push(close)?;
        let s = self.slow.push(close)?;
        let line = match (f, s) {
            (Some(fv), Some(sv)) if sv != 0.0 => Some(100.0 * (fv - sv) / sv),
            _ => None,
        };
        let signal = push_ema_opt(&mut self.signal, line)?;
        let histogram = match (line, signal) {
            (Some(l), Some(sig)) => Some(l - sig),
            _ => None,
        };
        let bar = OscBar {
            line,
            signal,
            histogram,
        };
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<OscBar>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<OscBar> {
        self.last
    }
}

pub fn ppo(closes: &[f64], params: PpoParams) -> FinanceResult<PpoSeries> {
    ValidatedPpo::new(params)?.compute_ppo(closes)
}

pub fn apo(closes: &[f64], params: ApoParams) -> FinanceResult<ApoSeries> {
    ValidatedPpo::new(params)?.compute_apo(closes)
}

fn ppo_validated(closes: &[f64], eng: ValidatedPpo) -> FinanceResult<PpoSeries> {
    let mut st = PpoState::new(eng.params)?;
    let bars = st.push_bars(closes)?;
    Ok(PpoSeries {
        ppo: bars.iter().map(|b| b.line).collect(),
        signal: bars.iter().map(|b| b.signal).collect(),
        histogram: bars.iter().map(|b| b.histogram).collect(),
        params: eng.params,
    })
}

fn apo_validated(closes: &[f64], eng: ValidatedPpo) -> FinanceResult<ApoSeries> {
    let mut st = ApoState::new(eng.params)?;
    let bars = st.push_bars(closes)?;
    Ok(ApoSeries {
        apo: bars.iter().map(|b| b.line).collect(),
        signal: bars.iter().map(|b| b.signal).collect(),
        histogram: bars.iter().map(|b| b.histogram).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct PpoSolution {
    series: PpoSeries,
    closes: Vec<f64>,
    formula: String,
}

impl PpoSolution {
    pub fn series(&self) -> &PpoSeries {
        &self.series
    }
    pub fn formula(&self) -> &str {
        &self.formula
    }
    pub fn print_table(&self) {
        print_osc_table(
            &self.closes,
            &self.series.ppo,
            &self.series.signal,
            &self.series.histogram,
            "ppo",
            None,
            None,
        );
    }
    pub fn print_table_locale(&self, locale: &num_format::Locale, precision: usize) {
        print_osc_table(
            &self.closes,
            &self.series.ppo,
            &self.series.signal,
            &self.series.histogram,
            "ppo",
            Some(locale),
            Some(precision),
        );
    }
}

#[derive(Clone, Debug)]
pub struct ApoSolution {
    series: ApoSeries,
    closes: Vec<f64>,
    formula: String,
}

impl ApoSolution {
    pub fn series(&self) -> &ApoSeries {
        &self.series
    }
    pub fn formula(&self) -> &str {
        &self.formula
    }
    pub fn print_table(&self) {
        print_osc_table(
            &self.closes,
            &self.series.apo,
            &self.series.signal,
            &self.series.histogram,
            "apo",
            None,
            None,
        );
    }
    pub fn print_table_locale(&self, locale: &num_format::Locale, precision: usize) {
        print_osc_table(
            &self.closes,
            &self.series.apo,
            &self.series.signal,
            &self.series.histogram,
            "apo",
            Some(locale),
            Some(precision),
        );
    }
}

fn print_osc_table(
    closes: &[f64],
    line: &[Option<f64>],
    signal: &[Option<f64>],
    hist: &[Option<f64>],
    line_name: &'static str,
    locale: Option<&num_format::Locale>,
    precision: Option<usize>,
) {
    let columns = columns_with_strings(&[
        ("period", "i", true),
        ("close", "f", true),
        (line_name, "f", true),
        ("signal", "f", true),
        ("hist", "f", true),
    ]);
    let data = closes
        .iter()
        .enumerate()
        .map(|(i, c)| {
            vec![
                i.to_string(),
                c.to_string(),
                opt_cell(line[i]),
                opt_cell(signal[i]),
                opt_cell(hist[i]),
            ]
        })
        .collect();
    print_table_locale_opt(&columns, data, locale, precision);
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{ppo_solution, PpoParams};
/// let c: Vec<f64> = (1..=50).map(|x| 100.0 + x as f64).collect();
/// let sol = ppo_solution(&c, PpoParams::standard()).unwrap();
/// assert!(sol.formula().contains("12"));
/// ```
pub fn ppo_solution(closes: &[f64], params: PpoParams) -> FinanceResult<PpoSolution> {
    let series = ppo(closes, params)?;
    Ok(PpoSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "PPO = 100 * (EMA({}) − EMA({})) / EMA({}); signal = EMA(PPO, {})",
            params.fast, params.slow, params.slow, params.signal
        ),
    })
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{apo_solution, ApoParams};
/// let c: Vec<f64> = (1..=50).map(|x| 100.0 + x as f64).collect();
/// let sol = apo_solution(&c, ApoParams::standard()).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn apo_solution(closes: &[f64], params: ApoParams) -> FinanceResult<ApoSolution> {
    let series = apo(closes, params)?;
    Ok(ApoSolution {
        series,
        closes: closes.to_vec(),
        formula: format!(
            "APO = EMA({}) − EMA({}); signal = EMA(APO, {})",
            params.fast, params.slow, params.signal
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::ta::{macd, MacdParams};

    #[test]
    fn apo_matches_macd_line() {
        let c: Vec<f64> = (1..=60).map(|x| 100.0 + x as f64 * 0.15).collect();
        let a = apo(&c, ApoParams::standard()).unwrap();
        let m = macd(&c, MacdParams::standard()).unwrap();
        assert_eq!(a.apo, m.macd);
        assert_eq!(a.signal, m.signal);
        assert_eq!(a.histogram, m.histogram);
    }

    #[test]
    fn ppo_hist_identity() {
        let c: Vec<f64> = (1..=60).map(|x| 80.0 + x as f64 * 0.2).collect();
        let s = ppo(&c, PpoParams::standard()).unwrap();
        for i in 0..c.len() {
            if let (Some(p), Some(sig), Some(h)) = (s.ppo[i], s.signal[i], s.histogram[i]) {
                assert!((h - (p - sig)).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn fast_not_lt_slow_err() {
        assert!(PpoState::new(PpoParams::new(26, 12, 9)).is_err());
        assert!(ApoState::new(ApoParams::new(10, 10, 9)).is_err());
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (1..=55).map(|x| 50.0 + (x as f64).sin()).collect();
        let p = PpoParams::new(5, 12, 4);
        let batch = ppo(&c, p).unwrap();
        let mut st = PpoState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.ppo[i], streamed[i].line);
        }
        let batch = apo(&c, p).unwrap();
        let mut st = ApoState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.apo[i], streamed[i].line);
        }
    }
}
