//! # Ichimoku Cloud
//!
//! Classic Hosoda Ichimoku (default **9 / 26 / 52**, displacement **26**):
//!
//! ```text
//! Tenkan-sen  = (max(high, conversion) + min(low, conversion)) / 2
//! Kijun-sen   = (max(high, base)       + min(low, base))       / 2
//! Senkou A    = (Tenkan + Kijun) / 2          // plot `displacement` bars ahead
//! Senkou B    = (max(high, span_b) + min(low, span_b)) / 2
//! Chikou      = close                         // plot `displacement` bars behind
//! ```
//!
//! Series length equals the input length. Span A/B are the values **computed on this bar**
//! (charting packages shift them forward). Chikou is this bar's close (shifted backward on a chart).
//! Warm-up: Tenkan after `conversion` bars, Kijun after `base`, Span B after `span_b`.
//!
//! ```
//! use finance_solution::stocks::ta::{ichimoku, IchimokuParams};
//! let high: Vec<f64> = (1..=60).map(|x| 10.0 + x as f64).collect();
//! let low: Vec<f64> = high.iter().map(|h| h - 1.0).collect();
//! let close: Vec<f64> = high.iter().map(|h| h - 0.5).collect();
//! let s = ichimoku(&high, &low, &close, IchimokuParams::standard()).unwrap();
//! assert!(s.tenkan[8].is_some());
//! assert!(s.kijun[25].is_some());
//! assert!(s.span_b[51].is_some());
//! assert_eq!(s.chikou[0], Some(close[0]));
//! ```

use crate::stocks::ta::common::{opt_cell, require_hlc};
use crate::stocks::ta::ring::{SlidingMax, SlidingMin};
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::util::primitives::PeriodLength;
use crate::{columns_with_strings, print_table_locale_opt};

/// Ichimoku lookbacks. Default is 9 / 26 / 52 with displacement 26.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IchimokuParams {
    pub conversion: usize,
    pub base: usize,
    pub span_b: usize,
    pub displacement: usize,
}

impl IchimokuParams {
    pub const fn new(conversion: usize, base: usize, span_b: usize, displacement: usize) -> Self {
        Self {
            conversion,
            base,
            span_b,
            displacement,
        }
    }

    /// Hosoda defaults: conversion 9, base 26, span B 52, displacement 26.
    pub const fn standard() -> Self {
        Self::new(9, 26, 52, 26)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedIchimoku {
    params: IchimokuParams,
}

impl ValidatedIchimoku {
    pub fn new(params: IchimokuParams) -> FinanceResult<Self> {
        PeriodLength::new(params.conversion)?;
        PeriodLength::new(params.base)?;
        PeriodLength::new(params.span_b)?;
        PeriodLength::new(params.displacement)?;
        Ok(Self { params })
    }

    pub fn params(self) -> IchimokuParams {
        self.params
    }

    pub fn compute(
        self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<IchimokuSeries> {
        ichimoku_validated(high, low, close, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IchimokuSeries {
    pub tenkan: Vec<Option<f64>>,
    pub kijun: Vec<Option<f64>>,
    pub span_a: Vec<Option<f64>>,
    pub span_b: Vec<Option<f64>>,
    pub chikou: Vec<Option<f64>>,
    pub params: IchimokuParams,
}

/// One Ichimoku bar. Lines still in warm-up are `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IchimokuBarOutput {
    pub tenkan: Option<f64>,
    pub kijun: Option<f64>,
    pub span_a: Option<f64>,
    pub span_b: Option<f64>,
    pub chikou: f64,
}

/// Incremental Ichimoku. After warm-up each [`push`](Self::push) is amortized O(1).
#[derive(Clone, Debug)]
pub struct IchimokuState {
    params: IchimokuParams,
    conv_high: SlidingMax,
    conv_low: SlidingMin,
    base_high: SlidingMax,
    base_low: SlidingMin,
    span_b_high: SlidingMax,
    span_b_low: SlidingMin,
    last: Option<IchimokuBarOutput>,
}

impl IchimokuState {
    pub fn new(params: IchimokuParams) -> FinanceResult<Self> {
        let _ = ValidatedIchimoku::new(params)?;
        Ok(Self {
            params,
            conv_high: SlidingMax::with_window(params.conversion),
            conv_low: SlidingMin::with_window(params.conversion),
            base_high: SlidingMax::with_window(params.base),
            base_low: SlidingMin::with_window(params.base),
            span_b_high: SlidingMax::with_window(params.span_b),
            span_b_low: SlidingMin::with_window(params.span_b),
            last: None,
        })
    }

    pub fn from_history(
        params: IchimokuParams,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low, close)?;
        Ok(s)
    }

    pub fn params(&self) -> IchimokuParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.conv_high.clear();
        self.conv_low.clear();
        self.base_high.clear();
        self.base_low.clear();
        self.span_b_high.clear();
        self.span_b_low.clear();
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64, close: f64) -> FinanceResult<IchimokuBarOutput> {
        require_finite("high", high)?;
        require_finite("low", low)?;
        require_finite("close", close)?;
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

        let conv_h = self.conv_high.push(high).unwrap();
        let conv_l = self.conv_low.push(low).unwrap();
        let base_h = self.base_high.push(high).unwrap();
        let base_l = self.base_low.push(low).unwrap();
        let sb_h = self.span_b_high.push(high).unwrap();
        let sb_l = self.span_b_low.push(low).unwrap();

        let tenkan = self.conv_high.is_full().then_some(0.5 * (conv_h + conv_l));
        let kijun = self.base_high.is_full().then_some(0.5 * (base_h + base_l));
        let span_a = match (tenkan, kijun) {
            (Some(t), Some(k)) => Some(0.5 * (t + k)),
            _ => None,
        };
        let span_b = self.span_b_high.is_full().then_some(0.5 * (sb_h + sb_l));

        let out = IchimokuBarOutput {
            tenkan,
            kijun,
            span_a,
            span_b,
            chikou: close,
        };
        self.last = Some(out);
        Ok(out)
    }

    pub fn push_bars(
        &mut self,
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Vec<IchimokuBarOutput>> {
        require_hlc(high, low, close)?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i], close[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<IchimokuBarOutput> {
        self.last
    }
}

pub fn ichimoku(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: IchimokuParams,
) -> FinanceResult<IchimokuSeries> {
    ValidatedIchimoku::new(params)?.compute(high, low, close)
}

fn ichimoku_validated(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    eng: ValidatedIchimoku,
) -> FinanceResult<IchimokuSeries> {
    let mut st = IchimokuState::new(eng.params)?;
    let bars = st.push_bars(high, low, close)?;
    let n = high.len();
    let mut tenkan = vec![None; n];
    let mut kijun = vec![None; n];
    let mut span_a = vec![None; n];
    let mut span_b = vec![None; n];
    let mut chikou = vec![None; n];
    for (i, b) in bars.into_iter().enumerate() {
        tenkan[i] = b.tenkan;
        kijun[i] = b.kijun;
        span_a[i] = b.span_a;
        span_b[i] = b.span_b;
        chikou[i] = Some(b.chikou);
    }
    Ok(IchimokuSeries {
        tenkan,
        kijun,
        span_a,
        span_b,
        chikou,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct IchimokuSolution {
    series: IchimokuSeries,
    close: Vec<f64>,
    formula: String,
}

impl IchimokuSolution {
    pub fn series(&self) -> &IchimokuSeries {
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
            ("tenkan", "f", true),
            ("kijun", "f", true),
            ("span_a", "f", true),
            ("span_b", "f", true),
            ("chikou", "f", true),
        ]);
        let n = self.close.len();
        let data = (0..n)
            .map(|i| {
                vec![
                    i.to_string(),
                    self.close[i].to_string(),
                    opt_cell(self.series.tenkan[i]),
                    opt_cell(self.series.kijun[i]),
                    opt_cell(self.series.span_a[i]),
                    opt_cell(self.series.span_b[i]),
                    opt_cell(self.series.chikou[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{ichimoku_solution, IchimokuParams};
/// let high: Vec<f64> = (1..=60).map(|x| 20.0 + x as f64).collect();
/// let low: Vec<f64> = high.iter().map(|h| h - 2.0).collect();
/// let close: Vec<f64> = high.iter().map(|h| h - 1.0).collect();
/// let sol = ichimoku_solution(&high, &low, &close, IchimokuParams::standard()).unwrap();
/// assert!(sol.series().tenkan[8].is_some());
/// ```
pub fn ichimoku_solution(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: IchimokuParams,
) -> FinanceResult<IchimokuSolution> {
    let series = ichimoku(high, low, close, params)?;
    Ok(IchimokuSolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "Ichimoku({},{},{},{}): tenkan/kijun/span midpoints; span A/B plot +disp, chikou −disp",
            params.conversion, params.base, params.span_b, params.displacement
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(n: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let high: Vec<f64> = (1..=n).map(|x| 10.0 + x as f64).collect();
        let low: Vec<f64> = high.iter().map(|h| h - 2.0).collect();
        let close: Vec<f64> = high.iter().map(|h| h - 1.0).collect();
        (high, low, close)
    }

    #[test]
    fn midpoint_on_rising_channel() {
        let (h, l, c) = bars(12);
        let s = ichimoku(&h, &l, &c, IchimokuParams::new(3, 5, 8, 3)).unwrap();
        assert!(s.tenkan[1].is_none());
        // Last 3 bars: highs 20,21,22 lows 18,19,20 → tenkan = (22+18)/2 = 20
        assert!((s.tenkan[11].unwrap() - 20.0).abs() < 1e-12);
        assert_eq!(s.chikou[11], Some(c[11]));
    }

    #[test]
    fn standard_warmup() {
        let (h, l, c) = bars(60);
        let s = ichimoku(&h, &l, &c, IchimokuParams::standard()).unwrap();
        assert!(s.tenkan[7].is_none());
        assert!(s.tenkan[8].is_some());
        assert!(s.kijun[24].is_none());
        assert!(s.kijun[25].is_some());
        assert!(s.span_a[25].is_some());
        assert!(s.span_b[50].is_none());
        assert!(s.span_b[51].is_some());
    }

    #[test]
    fn close_outside_bar_err() {
        let h = [10.0, 11.0];
        let l = [9.0, 10.0];
        let c = [9.5, 12.0];
        assert!(ichimoku(&h, &l, &c, IchimokuParams::new(1, 1, 1, 1)).is_err());
    }

    #[test]
    fn state_parity() {
        let (h, l, c) = bars(40);
        let p = IchimokuParams::new(3, 5, 8, 3);
        let batch = ichimoku(&h, &l, &c, p).unwrap();
        let mut st = IchimokuState::new(p).unwrap();
        let streamed = st.push_bars(&h, &l, &c).unwrap();
        for i in 0..h.len() {
            assert_eq!(batch.tenkan[i], streamed[i].tenkan);
            assert_eq!(batch.kijun[i], streamed[i].kijun);
            assert_eq!(batch.span_a[i], streamed[i].span_a);
            assert_eq!(batch.span_b[i], streamed[i].span_b);
            assert_eq!(batch.chikou[i], Some(streamed[i].chikou));
        }
    }

    #[test]
    fn rejects_zero_period() {
        assert!(IchimokuState::new(IchimokuParams::new(0, 26, 52, 26)).is_err());
    }
}
