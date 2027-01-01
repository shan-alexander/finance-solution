//! # Know Sure Thing (KST)
//!
//! Weighted sum of smoothed ROCs (Pring):
//!
//! ```text
//! RCMA1 = SMA(ROC(10), 10)
//! RCMA2 = SMA(ROC(15), 10)
//! RCMA3 = SMA(ROC(20), 10)
//! RCMA4 = SMA(ROC(30), 15)
//! KST   = 1*RCMA1 + 2*RCMA2 + 3*RCMA3 + 4*RCMA4
//! Signal = SMA(KST, 9)
//! ```
//!
//! Defaults above. ROC is in percent.
//!
//! ```
//! use finance_solution::stocks::ta::{kst, KstParams};
//! let c: Vec<f64> = (1..=80).map(|x| 100.0 + x as f64 * 0.2).collect();
//! let s = kst(&c, KstParams::standard()).unwrap();
//! assert!(s.last().is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, push_sma_opt, validate_series};
use crate::stocks::ta::momentum::{MomParams, MomState};
use crate::stocks::ta::moving_average::SmaState;
use crate::util::error::FinanceResult;
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// KST parameter pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KstParams {
    pub roc1: usize,
    pub roc2: usize,
    pub roc3: usize,
    pub roc4: usize,
    pub sma1: usize,
    pub sma2: usize,
    pub sma3: usize,
    pub sma4: usize,
    pub signal: usize,
}

impl KstParams {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        roc1: usize,
        roc2: usize,
        roc3: usize,
        roc4: usize,
        sma1: usize,
        sma2: usize,
        sma3: usize,
        sma4: usize,
        signal: usize,
    ) -> Self {
        Self {
            roc1,
            roc2,
            roc3,
            roc4,
            sma1,
            sma2,
            sma3,
            sma4,
            signal,
        }
    }

    /// Classic Pring daily pack.
    pub const fn standard() -> Self {
        Self::new(10, 15, 20, 30, 10, 10, 10, 15, 9)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedKst {
    params: KstParams,
}

impl ValidatedKst {
    pub fn new(params: KstParams) -> FinanceResult<Self> {
        PeriodLength::new(params.roc1)?;
        PeriodLength::new(params.roc2)?;
        PeriodLength::new(params.roc3)?;
        PeriodLength::new(params.roc4)?;
        PeriodLength::new(params.sma1)?;
        PeriodLength::new(params.sma2)?;
        PeriodLength::new(params.sma3)?;
        PeriodLength::new(params.sma4)?;
        PeriodLength::new(params.signal)?;
        Ok(Self { params })
    }

    pub fn params(self) -> KstParams {
        self.params
    }

    pub fn compute(self, closes: &[f64]) -> FinanceResult<KstSeries> {
        kst_validated(closes, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KstSeries {
    pub kst: Vec<Option<f64>>,
    pub signal: Vec<Option<f64>>,
    pub params: KstParams,
}

impl KstSeries {
    pub fn last(&self) -> Option<(f64, f64)> {
        let k = self.kst.iter().rev().find_map(|x| *x)?;
        let s = self.signal.iter().rev().find_map(|x| *x)?;
        Some((k, s))
    }
}

/// One-bar KST output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KstBar {
    pub kst: Option<f64>,
    pub signal: Option<f64>,
}

/// Incremental KST.
#[derive(Clone, Debug)]
pub struct KstState {
    params: KstParams,
    roc1: MomState,
    roc2: MomState,
    roc3: MomState,
    roc4: MomState,
    sma1: SmaState,
    sma2: SmaState,
    sma3: SmaState,
    sma4: SmaState,
    signal: SmaState,
    last: Option<KstBar>,
}

impl KstState {
    pub fn new(params: KstParams) -> FinanceResult<Self> {
        let _ = ValidatedKst::new(params)?;
        Ok(Self {
            params,
            roc1: MomState::new(MomParams::new(params.roc1))?,
            roc2: MomState::new(MomParams::new(params.roc2))?,
            roc3: MomState::new(MomParams::new(params.roc3))?,
            roc4: MomState::new(MomParams::new(params.roc4))?,
            sma1: SmaState::new(params.sma1)?,
            sma2: SmaState::new(params.sma2)?,
            sma3: SmaState::new(params.sma3)?,
            sma4: SmaState::new(params.sma4)?,
            signal: SmaState::new(params.signal)?,
            last: None,
        })
    }

    pub fn from_history(params: KstParams, closes: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(closes)?;
        Ok(s)
    }

    pub fn params(&self) -> KstParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.roc1.reset();
        self.roc2.reset();
        self.roc3.reset();
        self.roc4.reset();
        self.sma1.reset();
        self.sma2.reset();
        self.sma3.reset();
        self.sma4.reset();
        self.signal.reset();
        self.last = None;
    }

    pub fn push(&mut self, close: f64) -> FinanceResult<KstBar> {
        let r1 = self.roc1.push(close)?.and_then(|b| b.roc);
        let r2 = self.roc2.push(close)?.and_then(|b| b.roc);
        let r3 = self.roc3.push(close)?.and_then(|b| b.roc);
        let r4 = self.roc4.push(close)?.and_then(|b| b.roc);
        let s1 = push_sma_opt(&mut self.sma1, r1)?;
        let s2 = push_sma_opt(&mut self.sma2, r2)?;
        let s3 = push_sma_opt(&mut self.sma3, r3)?;
        let s4 = push_sma_opt(&mut self.sma4, r4)?;
        let kst = match (s1, s2, s3, s4) {
            (Some(a), Some(b), Some(c), Some(d)) => Some(a + 2.0 * b + 3.0 * c + 4.0 * d),
            _ => None,
        };
        let signal = push_sma_opt(&mut self.signal, kst)?;
        let bar = KstBar { kst, signal };
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(&mut self, closes: &[f64]) -> FinanceResult<Vec<KstBar>> {
        validate_series("close", closes)?;
        let mut out = Vec::with_capacity(closes.len());
        for &c in closes {
            out.push(self.push(c)?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<KstBar> {
        self.last
    }
}

pub fn kst(closes: &[f64], params: KstParams) -> FinanceResult<KstSeries> {
    ValidatedKst::new(params)?.compute(closes)
}

fn kst_validated(closes: &[f64], eng: ValidatedKst) -> FinanceResult<KstSeries> {
    let mut st = KstState::new(eng.params)?;
    let bars = st.push_bars(closes)?;
    Ok(KstSeries {
        kst: bars.iter().map(|b| b.kst).collect(),
        signal: bars.iter().map(|b| b.signal).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct KstSolution {
    series: KstSeries,
    closes: Vec<f64>,
    formula: String,
}

impl KstSolution {
    pub fn series(&self) -> &KstSeries {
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
            ("kst", "f", true),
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
                    opt_cell(self.series.kst[i]),
                    opt_cell(self.series.signal[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{kst_solution, KstParams};
/// let c: Vec<f64> = (1..=80).map(|x| 50.0 + x as f64 * 0.3).collect();
/// let sol = kst_solution(&c, KstParams::standard()).unwrap();
/// assert!(sol.series().last().is_some());
/// ```
pub fn kst_solution(closes: &[f64], params: KstParams) -> FinanceResult<KstSolution> {
    let series = kst(closes, params)?;
    Ok(KstSolution {
        series,
        closes: closes.to_vec(),
        formula: "KST = RCMA1 + 2*RCMA2 + 3*RCMA3 + 4*RCMA4; signal = SMA(KST)".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rising_path_defined() {
        let c: Vec<f64> = (1..=80).map(|x| 100.0 + x as f64).collect();
        let s = kst(&c, KstParams::standard()).unwrap();
        assert!(s.kst.iter().take(40).all(|x| x.is_none()));
        assert!(s.last().is_some());
        assert!(s.kst.iter().rev().find_map(|x| *x).unwrap() > 0.0);
    }

    #[test]
    fn short_pack_warmup() {
        let c: Vec<f64> = (1..=40).map(|x| 20.0 + x as f64 * 0.1).collect();
        let p = KstParams::new(3, 4, 5, 6, 3, 3, 3, 3, 3);
        let s = kst(&c, p).unwrap();
        assert!(s.last().is_some());
    }

    #[test]
    fn state_parity() {
        let c: Vec<f64> = (0..70)
            .map(|i| 40.0 + (i as f64 * 0.2).sin() * 2.0 + i as f64 * 0.05)
            .collect();
        let p = KstParams::new(4, 5, 6, 8, 3, 3, 3, 4, 3);
        let batch = kst(&c, p).unwrap();
        let mut st = KstState::new(p).unwrap();
        let streamed = st.push_bars(&c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.kst[i], streamed[i].kst);
            assert_eq!(batch.signal[i], streamed[i].signal);
        }
    }
}
