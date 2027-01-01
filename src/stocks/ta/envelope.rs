//! # Moving-average envelopes
//!
//! ```text
//! middle = MA(close, period)     // SMA or EMA
//! upper  = middle * (1 + percent/100)
//! lower  = middle * (1 − percent/100)
//! ```
//!
//! Default **SMA 20** with **2.5%** bands.
//!
//! ```
//! use finance_solution::stocks::ta::{envelope, EnvelopeParams};
//! let c = vec![100.0; 25];
//! let s = envelope(&c, EnvelopeParams::standard()).unwrap();
//! assert_eq!(s.middle[19], Some(100.0));
//! assert!((s.upper[19].unwrap() - 102.5).abs() < 1e-12);
//! ```

use crate::stocks::ta::common::{opt_cell, validate_series};
use crate::stocks::ta::moving_average::{EmaState, SmaState};
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Which moving average sits in the middle of the envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum EnvelopeMa {
    #[default]
    Sma,
    Ema,
}

/// Envelope parameter pack. `percent` is in percent units (`2.5` = 2.5%).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvelopeParams {
    pub period: usize,
    pub percent: f64,
    pub ma: EnvelopeMa,
}

impl EnvelopeParams {
    pub const fn new(period: usize, percent: f64, ma: EnvelopeMa) -> Self {
        Self {
            period,
            percent,
            ma,
        }
    }

    /// SMA 20 ± 2.5%.
    pub const fn standard() -> Self {
        Self::new(20, 2.5, EnvelopeMa::Sma)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidatedEnvelope {
    params: EnvelopeParams,
}

impl ValidatedEnvelope {
    pub fn new(params: EnvelopeParams) -> FinanceResult<Self> {
        PeriodLength::new(params.period)?;
        require_finite("percent", params.percent)?;
        if params.percent < 0.0 {
            return Err(FinanceError::Unsolvable {
                message: "envelope percent must be non-negative",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> EnvelopeParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<EnvelopeSeries> {
        envelope_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnvelopeSeries {
    pub middle: Vec<Option<f64>>,
    pub upper: Vec<Option<f64>>,
    pub lower: Vec<Option<f64>>,
    pub params: EnvelopeParams,
}

/// One-bar envelope output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvelopeBar {
    pub middle: f64,
    pub upper: f64,
    pub lower: f64,
}

#[derive(Clone, Debug)]
enum MaLeg {
    Sma(SmaState),
    Ema(EmaState),
}

impl MaLeg {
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

/// Incremental envelope.
#[derive(Clone, Debug)]
pub struct EnvelopeState {
    params: EnvelopeParams,
    ma: MaLeg,
    last: Option<EnvelopeBar>,
}

impl EnvelopeState {
    pub fn new(params: EnvelopeParams) -> FinanceResult<Self> {
        let _ = ValidatedEnvelope::new(params)?;
        let ma = match params.ma {
            EnvelopeMa::Sma => MaLeg::Sma(SmaState::new(params.period)?),
            EnvelopeMa::Ema => MaLeg::Ema(EmaState::new(params.period)?),
        };
        Ok(Self {
            params,
            ma,
            last: None,
        })
    }

    pub fn from_history(params: EnvelopeParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> EnvelopeParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.ma.reset();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<Option<EnvelopeBar>> {
        let mid = self.ma.push(close)?;
        let bar = mid.map(|m| {
            let k = self.params.percent / 100.0;
            EnvelopeBar {
                middle: m,
                upper: m * (1.0 + k),
                lower: m * (1.0 - k),
            }
        });
        self.last = bar;
        Ok(bar)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<Option<EnvelopeBar>>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<EnvelopeBar> {
        self.last
    }
}

pub fn envelope(closes: &[f64], params: EnvelopeParams) -> FinanceResult<EnvelopeSeries> {
    ValidatedEnvelope::new(params)?.compute(closes)
}

fn envelope_validated(closes: &[f64], eng: ValidatedEnvelope) -> FinanceResult<EnvelopeSeries> {
    let mut st = EnvelopeState::new(eng.params)?;
    let bars = st.push_bars(closes)?;
    let n = bars.len();
    let mut middle = vec![None; n];
    let mut upper = vec![None; n];
    let mut lower = vec![None; n];
    for (i, bar) in bars.into_iter().enumerate() {
        if let Some(b) = bar {
            middle[i] = Some(b.middle);
            upper[i] = Some(b.upper);
            lower[i] = Some(b.lower);
        }
    }
    Ok(EnvelopeSeries {
        middle,
        upper,
        lower,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct EnvelopeSolution {
    series: EnvelopeSeries,
    closes: Vec<f64>,
    formula: String,
}

impl EnvelopeSolution {
    pub fn series(&self) -> &EnvelopeSeries {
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
            ("middle", "f", true),
            ("upper", "f", true),
            ("lower", "f", true),
        ]);
        let data = self
            .closes
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.middle[i]),
                    opt_cell(self.series.upper[i]),
                    opt_cell(self.series.lower[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{envelope_solution, EnvelopeParams};
/// let c: Vec<f64> = (1..=25).map(|x| 50.0 + x as f64).collect();
/// let sol = envelope_solution(&c, EnvelopeParams::standard()).unwrap();
/// assert!(sol.formula().contains("2.5"));
/// ```
pub fn envelope_solution(
    closes: &[f64],
    params: EnvelopeParams,
) -> FinanceResult<EnvelopeSolution> {
    let series = envelope(closes, params)?;
    let ma = match params.ma {
        EnvelopeMa::Sma => "SMA",
        EnvelopeMa::Ema => "EMA",
    };
    Ok(EnvelopeSolution {
        series,
        closes: closes.to_vec(),
        formula: format!("Envelope: {ma}({}) ± {}%", params.period, params.percent),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_bands() {
        let c = vec![100.0; 25];
        let s = envelope(&c, EnvelopeParams::standard()).unwrap();
        assert_eq!(s.middle[19], Some(100.0));
        assert!((s.upper[19].unwrap() - 102.5).abs() < 1e-12);
        assert!((s.lower[19].unwrap() - 97.5).abs() < 1e-12);
    }

    #[test]
    fn ema_envelope_warms_up() {
        let c: Vec<f64> = (1..=15).map(|x| x as f64).collect();
        let s = envelope(&c, EnvelopeParams::new(5, 1.0, EnvelopeMa::Ema)).unwrap();
        assert!(s.middle[3].is_none());
        assert!(s.middle[4].is_some());
    }

    #[test]
    fn negative_percent_err() {
        assert!(EnvelopeState::new(EnvelopeParams::new(10, -1.0, EnvelopeMa::Sma)).is_err());
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..30).map(|i| 40.0 + i as f64 * 0.1).collect();
        let p = EnvelopeParams::standard();
        let batch = envelope(&c, p).unwrap();
        let mut st = EnvelopeState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.middle[i], streamed[i].map(|b| b.middle));
        }
    }
}
