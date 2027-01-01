//! # Pivot Points Standard
//!
//! Levels for the **current** bar from the **previous** bar (the crate does not own
//! session calendars; pass already-aggregated period bars).
//!
//! Types match TradingView / TWS Pivot Points Standard: Traditional, Fibonacci,
//! Woodie, Classic, DM, Camarilla. Woodie uses the current open; DM uses the
//! previous open and close.
//!
//! ```
//! use finance_solution::stocks::ta::{pivot_points, PivotParams, PivotType};
//! let o = [10.0, 10.4];
//! let h = [11.0, 11.2];
//! let l = [9.0, 10.1];
//! let c = [10.5, 10.8];
//! let s = pivot_points(&o, &h, &l, &c, PivotParams::traditional()).unwrap();
//! assert!(s.bars[0].is_none());
//! let p = (11.0 + 9.0 + 10.5) / 3.0;
//! assert!((s.bars[1].unwrap().p - p).abs() < 1e-12);
//! ```

use crate::stocks::ta::common::{opt_cell, require_ohlc, require_ohlc_bar};
use crate::util::error::FinanceResult;
use crate::{columns_with_strings, print_table_locale_opt};

/// Pivot Points Standard type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum PivotType {
    #[default]
    Traditional,
    Fibonacci,
    Woodie,
    Classic,
    Dm,
    Camarilla,
}

/// Pivot pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PivotParams {
    pub kind: PivotType,
}

impl PivotParams {
    pub const fn new(kind: PivotType) -> Self {
        Self { kind }
    }

    pub const fn traditional() -> Self {
        Self::new(PivotType::Traditional)
    }
}

impl Default for PivotParams {
    fn default() -> Self {
        Self::traditional()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ValidatedPivot {
    params: PivotParams,
}

impl ValidatedPivot {
    pub fn new(params: PivotParams) -> FinanceResult<Self> {
        Ok(Self { params })
    }

    pub fn params(self) -> PivotParams {
        self.params
    }

    pub fn compute(
        self,
        open: &[f64],
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<PivotSeries> {
        pivot_validated(open, high, low, close, self)
    }
}

/// One period's pivot, resistance, and support. Unused slots are `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PivotBar {
    pub p: f64,
    pub r: [Option<f64>; 5],
    pub s: [Option<f64>; 5],
}

#[derive(Clone, Debug, PartialEq)]
pub struct PivotSeries {
    pub bars: Vec<Option<PivotBar>>,
    pub params: PivotParams,
}

impl PivotSeries {
    pub fn last(&self) -> Option<PivotBar> {
        self.bars.iter().rev().find_map(|x| *x)
    }
}

/// Incremental pivot points. The first bar is `None` (no previous period).
#[derive(Clone, Debug)]
pub struct PivotState {
    params: PivotParams,
    prev: Option<(f64, f64, f64, f64)>,
    last: Option<PivotBar>,
}

impl PivotState {
    pub fn new(params: PivotParams) -> FinanceResult<Self> {
        let _ = ValidatedPivot::new(params)?;
        Ok(Self {
            params,
            prev: None,
            last: None,
        })
    }

    pub fn from_history(
        params: PivotParams,
        open: &[f64],
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(open, high, low, close)?;
        Ok(s)
    }

    pub fn params(&self) -> PivotParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev = None;
        self.last = None;
    }

    pub fn push(
        &mut self,
        open: f64,
        high: f64,
        low: f64,
        close: f64,
    ) -> FinanceResult<Option<PivotBar>> {
        require_ohlc_bar(open, high, low, close)?;
        let out = match self.prev {
            None => None,
            Some((po, ph, pl, pc)) => Some(pivot_levels(self.params.kind, po, ph, pl, pc, open)),
        };
        self.prev = Some((open, high, low, close));
        self.last = out;
        Ok(out)
    }

    pub fn push_bars(
        &mut self,
        open: &[f64],
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Vec<Option<PivotBar>>> {
        require_ohlc(open, high, low, close)?;
        let mut out = Vec::with_capacity(open.len());
        for i in 0..open.len() {
            out.push(self.push(open[i], high[i], low[i], close[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<PivotBar> {
        self.last
    }
}

fn levels(p: f64, r: [Option<f64>; 5], s: [Option<f64>; 5]) -> PivotBar {
    PivotBar { p, r, s }
}

fn pivot_levels(
    kind: PivotType,
    prev_open: f64,
    prev_high: f64,
    prev_low: f64,
    prev_close: f64,
    curr_open: f64,
) -> PivotBar {
    let range = prev_high - prev_low;
    match kind {
        PivotType::Traditional => {
            let p = (prev_high + prev_low + prev_close) / 3.0;
            levels(
                p,
                [
                    Some(2.0 * p - prev_low),
                    Some(p + range),
                    Some(2.0 * p + (prev_high - 2.0 * prev_low)),
                    Some(3.0 * p + (prev_high - 3.0 * prev_low)),
                    Some(4.0 * p + (prev_high - 4.0 * prev_low)),
                ],
                [
                    Some(2.0 * p - prev_high),
                    Some(p - range),
                    Some(2.0 * p - (2.0 * prev_high - prev_low)),
                    Some(3.0 * p - (3.0 * prev_high - prev_low)),
                    Some(4.0 * p - (4.0 * prev_high - prev_low)),
                ],
            )
        }
        PivotType::Fibonacci => {
            let p = (prev_high + prev_low + prev_close) / 3.0;
            levels(
                p,
                [
                    Some(p + 0.382 * range),
                    Some(p + 0.618 * range),
                    Some(p + range),
                    None,
                    None,
                ],
                [
                    Some(p - 0.382 * range),
                    Some(p - 0.618 * range),
                    Some(p - range),
                    None,
                    None,
                ],
            )
        }
        PivotType::Woodie => {
            let p = (prev_high + prev_low + 2.0 * curr_open) / 4.0;
            let r3 = prev_high + 2.0 * (p - prev_low);
            let s3 = prev_low - 2.0 * (prev_high - p);
            levels(
                p,
                [
                    Some(2.0 * p - prev_low),
                    Some(p + range),
                    Some(r3),
                    Some(r3 + range),
                    None,
                ],
                [
                    Some(2.0 * p - prev_high),
                    Some(p - range),
                    Some(s3),
                    Some(s3 - range),
                    None,
                ],
            )
        }
        PivotType::Classic => {
            let p = (prev_high + prev_low + prev_close) / 3.0;
            levels(
                p,
                [
                    Some(2.0 * p - prev_low),
                    Some(p + range),
                    Some(p + 2.0 * range),
                    Some(p + 3.0 * range),
                    None,
                ],
                [
                    Some(2.0 * p - prev_high),
                    Some(p - range),
                    Some(p - 2.0 * range),
                    Some(p - 3.0 * range),
                    None,
                ],
            )
        }
        PivotType::Dm => {
            let x = if prev_close == prev_open {
                prev_high + prev_low + 2.0 * prev_close
            } else if prev_close > prev_open {
                2.0 * prev_high + prev_low + prev_close
            } else {
                2.0 * prev_low + prev_high + prev_close
            };
            levels(
                x / 4.0,
                [Some(x / 2.0 - prev_low), None, None, None, None],
                [Some(x / 2.0 - prev_high), None, None, None, None],
            )
        }
        PivotType::Camarilla => {
            let p = (prev_high + prev_low + prev_close) / 3.0;
            let (r5, s5) = if prev_low > 0.0 {
                let r5 = (prev_high / prev_low) * prev_close;
                (Some(r5), Some(prev_close - (r5 - prev_close)))
            } else {
                (None, None)
            };
            levels(
                p,
                [
                    Some(prev_close + 1.1 * range / 12.0),
                    Some(prev_close + 1.1 * range / 6.0),
                    Some(prev_close + 1.1 * range / 4.0),
                    Some(prev_close + 1.1 * range / 2.0),
                    r5,
                ],
                [
                    Some(prev_close - 1.1 * range / 12.0),
                    Some(prev_close - 1.1 * range / 6.0),
                    Some(prev_close - 1.1 * range / 4.0),
                    Some(prev_close - 1.1 * range / 2.0),
                    s5,
                ],
            )
        }
    }
}

pub fn pivot_points(
    open: &[f64],
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: PivotParams,
) -> FinanceResult<PivotSeries> {
    ValidatedPivot::new(params)?.compute(open, high, low, close)
}

fn pivot_validated(
    open: &[f64],
    high: &[f64],
    low: &[f64],
    close: &[f64],
    eng: ValidatedPivot,
) -> FinanceResult<PivotSeries> {
    let mut st = PivotState::new(eng.params)?;
    let bars = st.push_bars(open, high, low, close)?;
    Ok(PivotSeries {
        bars,
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct PivotSolution {
    series: PivotSeries,
    close: Vec<f64>,
    formula: String,
}

impl PivotSolution {
    pub fn series(&self) -> &PivotSeries {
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
            ("p", "f", true),
            ("r1", "f", true),
            ("s1", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let bar = self.series.bars[i];
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(bar.map(|b| b.p)),
                    opt_cell(bar.and_then(|b| b.r[0])),
                    opt_cell(bar.and_then(|b| b.s[0])),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{pivot_points_solution, PivotParams};
/// let o = [10.0, 10.4];
/// let h = [11.0, 11.2];
/// let l = [9.0, 10.1];
/// let c = [10.5, 10.8];
/// let sol = pivot_points_solution(&o, &h, &l, &c, PivotParams::traditional()).unwrap();
/// assert!(sol.series().bars[1].is_some());
/// ```
pub fn pivot_points_solution(
    open: &[f64],
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: PivotParams,
) -> FinanceResult<PivotSolution> {
    let series = pivot_points(open, high, low, close, params)?;
    Ok(PivotSolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "Pivot Points Standard ({:?}) from the previous bar",
            params.kind
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
        (
            vec![10.0, 10.4, 10.6],
            vec![11.0, 11.2, 11.5],
            vec![9.0, 10.1, 10.2],
            vec![10.5, 10.8, 11.0],
        )
    }

    #[test]
    fn traditional_from_prior_bar() {
        let (o, h, l, c) = sample();
        let s = pivot_points(&o, &h, &l, &c, PivotParams::traditional()).unwrap();
        assert!(s.bars[0].is_none());
        let p = (11.0 + 9.0 + 10.5) / 3.0;
        let bar = s.bars[1].unwrap();
        assert!((bar.p - p).abs() < 1e-12);
        assert!((bar.r[0].unwrap() - (2.0 * p - 9.0)).abs() < 1e-12);
        assert!((bar.s[0].unwrap() - (2.0 * p - 11.0)).abs() < 1e-12);
        assert!(bar.r[4].is_some());
    }

    #[test]
    fn woodie_uses_current_open() {
        let (o, h, l, c) = sample();
        let s = pivot_points(&o, &h, &l, &c, PivotParams::new(PivotType::Woodie)).unwrap();
        let p = (11.0 + 9.0 + 2.0 * 10.4) / 4.0;
        assert!((s.bars[1].unwrap().p - p).abs() < 1e-12);
    }

    #[test]
    fn dm_only_r1_s1() {
        let (o, h, l, c) = sample();
        let s = pivot_points(&o, &h, &l, &c, PivotParams::new(PivotType::Dm)).unwrap();
        let bar = s.bars[1].unwrap();
        assert!(bar.r[0].is_some());
        assert!(bar.r[1].is_none());
    }

    #[test]
    fn state_parity() {
        let (o, h, l, c) = sample();
        let p = PivotParams::new(PivotType::Camarilla);
        let batch = pivot_points(&o, &h, &l, &c, p).unwrap();
        let mut st = PivotState::new(p).unwrap();
        let streamed = st.push_bars(&o, &h, &l, &c).unwrap();
        assert_eq!(batch.bars, streamed);
    }
}
