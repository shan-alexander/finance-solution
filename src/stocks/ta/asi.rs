//! # Swing Index and Accumulation Swing Index
//!
//! Wilder Swing Index compares this bar's OHLC with the prior bar:
//!
//! ```text
//! N  = (C − C1) + ½(C − O) + ¼(C1 − O1)
//! K  = max(|H − C1|, |L − C1|)
//! R  = f(|H − C1|, |L − C1|, H − L, |C1 − O1|)
//! SI = 50 × (N / R) × (K / T)     // 0 if R = 0
//! ASI_0 = 0;  ASI_t = ASI_{t−1} + SI_t
//! ```
//!
//! `T` is the limit move (TA-Lib default **3**). Stocks have no daily limit; a large
//! `T` rescales SI without changing the sign or the shape of ASI.
//!
//! ```
//! use finance_solution::stocks::ta::{asi, AsiParams};
//! let o = [10.0, 10.5, 11.0];
//! let h = [10.5, 11.2, 11.4];
//! let l = [9.8, 10.3, 10.7];
//! let c = [10.2, 11.0, 11.1];
//! let s = asi(&o, &h, &l, &c, AsiParams::limit_3()).unwrap();
//! assert!(s.si[0].is_none());
//! assert_eq!(s.asi[0], Some(0.0));
//! assert!(s.si[1].is_some());
//! ```

use crate::stocks::ta::common::{opt_cell, require_ohlc, require_ohlc_bar};
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::{columns_with_strings, print_table_locale_opt};

/// ASI / SI pack. `limit_move` is Wilder's `T`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AsiParams {
    pub limit_move: f64,
}

impl AsiParams {
    pub const fn new(limit_move: f64) -> Self {
        Self { limit_move }
    }

    /// TA-Lib default limit move of 3.
    pub const fn limit_3() -> Self {
        Self { limit_move: 3.0 }
    }
}

impl Default for AsiParams {
    fn default() -> Self {
        Self::limit_3()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidatedAsi {
    params: AsiParams,
}

impl ValidatedAsi {
    pub fn new(params: AsiParams) -> FinanceResult<Self> {
        require_finite("limit_move", params.limit_move)?;
        if params.limit_move <= 0.0 {
            return Err(FinanceError::Unsolvable {
                message: "ASI limit_move must be > 0",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> AsiParams {
        self.params
    }

    pub fn compute(
        self,
        open: &[f64],
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<AsiSeries> {
        asi_validated(open, high, low, close, self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AsiSeries {
    pub si: Vec<Option<f64>>,
    pub asi: Vec<Option<f64>>,
    pub params: AsiParams,
}

impl AsiSeries {
    pub fn last(&self) -> Option<(f64, f64)> {
        let n = self.asi.len();
        if n == 0 {
            return None;
        }
        Some((self.si[n - 1]?, self.asi[n - 1]?))
    }
}

/// One-bar SI / ASI output. On bar 0, `si` is `None` and `asi` is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AsiBar {
    pub si: Option<f64>,
    pub asi: f64,
}

/// Incremental Swing Index / ASI.
#[derive(Clone, Debug)]
pub struct AsiState {
    params: AsiParams,
    prev: Option<(f64, f64, f64, f64)>,
    asi: f64,
    last: Option<AsiBar>,
}

impl AsiState {
    pub fn new(params: AsiParams) -> FinanceResult<Self> {
        let _ = ValidatedAsi::new(params)?;
        Ok(Self {
            params,
            prev: None,
            asi: 0.0,
            last: None,
        })
    }

    pub fn from_history(
        params: AsiParams,
        open: &[f64],
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(open, high, low, close)?;
        Ok(s)
    }

    pub fn params(&self) -> AsiParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.prev = None;
        self.asi = 0.0;
        self.last = None;
    }

    pub fn push(&mut self, open: f64, high: f64, low: f64, close: f64) -> FinanceResult<AsiBar> {
        require_ohlc_bar(open, high, low, close)?;
        let bar = match self.prev {
            None => {
                self.asi = 0.0;
                AsiBar { si: None, asi: 0.0 }
            }
            Some((o1, _h1, _l1, c1)) => {
                let si = swing_index(open, high, low, close, o1, c1, self.params.limit_move);
                self.asi += si;
                AsiBar {
                    si: Some(si),
                    asi: self.asi,
                }
            }
        };
        self.prev = Some((open, high, low, close));
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(
        &mut self,
        open: &[f64],
        high: &[f64],
        low: &[f64],
        close: &[f64],
    ) -> FinanceResult<Vec<AsiBar>> {
        require_ohlc(open, high, low, close)?;
        let mut out = Vec::with_capacity(open.len());
        for i in 0..open.len() {
            out.push(self.push(open[i], high[i], low[i], close[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<AsiBar> {
        self.last
    }
}

fn swing_index(
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    prev_open: f64,
    prev_close: f64,
    limit_move: f64,
) -> f64 {
    let a = (high - prev_close).abs();
    let b = (low - prev_close).abs();
    let d = high - low;
    let q = 0.25 * (prev_close - prev_open).abs();
    let k = a.max(b);
    let r = if a >= b && a >= d {
        a - 0.5 * b + q
    } else if b >= d {
        b - 0.5 * a + q
    } else {
        d + q
    };
    if r == 0.0 {
        return 0.0;
    }
    let n = (close - prev_close) + 0.5 * (close - open) + 0.25 * (prev_close - prev_open);
    50.0 * (n / r) * (k / limit_move)
}

pub fn asi(
    open: &[f64],
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: AsiParams,
) -> FinanceResult<AsiSeries> {
    ValidatedAsi::new(params)?.compute(open, high, low, close)
}

/// Wilder Swing Index only (ASI without the running total).
pub fn swing_index_series(
    open: &[f64],
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: AsiParams,
) -> FinanceResult<Vec<Option<f64>>> {
    Ok(asi(open, high, low, close, params)?.si)
}

fn asi_validated(
    open: &[f64],
    high: &[f64],
    low: &[f64],
    close: &[f64],
    eng: ValidatedAsi,
) -> FinanceResult<AsiSeries> {
    let mut st = AsiState::new(eng.params)?;
    let bars = st.push_bars(open, high, low, close)?;
    Ok(AsiSeries {
        si: bars.iter().map(|b| b.si).collect(),
        asi: bars.iter().map(|b| Some(b.asi)).collect(),
        params: eng.params,
    })
}

#[derive(Clone, Debug)]
pub struct AsiSolution {
    series: AsiSeries,
    close: Vec<f64>,
    formula: String,
}

impl AsiSolution {
    pub fn series(&self) -> &AsiSeries {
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
            ("si", "f", true),
            ("asi", "f", true),
        ]);
        let data = self
            .close
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    i.to_string(),
                    c.to_string(),
                    opt_cell(self.series.si[i]),
                    opt_cell(self.series.asi[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{asi_solution, AsiParams};
/// let o = [10.0, 10.5];
/// let h = [10.5, 11.2];
/// let l = [9.8, 10.3];
/// let c = [10.2, 11.0];
/// let sol = asi_solution(&o, &h, &l, &c, AsiParams::limit_3()).unwrap();
/// assert_eq!(sol.series().asi[0], Some(0.0));
/// ```
pub fn asi_solution(
    open: &[f64],
    high: &[f64],
    low: &[f64],
    close: &[f64],
    params: AsiParams,
) -> FinanceResult<AsiSolution> {
    let series = asi(open, high, low, close, params)?;
    Ok(AsiSolution {
        series,
        close: close.to_vec(),
        formula: format!(
            "SI = 50×(N/R)×(K/T), T={}; ASI = cumulative SI (ASI_0 = 0)",
            params.limit_move
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_bar_seeds_zero() {
        let o = [10.0, 10.5, 11.0];
        let h = [10.5, 11.2, 11.4];
        let l = [9.8, 10.3, 10.7];
        let c = [10.2, 11.0, 11.1];
        let s = asi(&o, &h, &l, &c, AsiParams::limit_3()).unwrap();
        assert!(s.si[0].is_none());
        assert_eq!(s.asi[0], Some(0.0));
        assert!(s.si[1].unwrap() > 0.0);
        assert!((s.asi[2].unwrap() - (s.si[1].unwrap() + s.si[2].unwrap())).abs() < 1e-12);
    }

    #[test]
    fn r_zero_si_is_zero() {
        // Identical bars: H=L=C=O and prior close equal → R can be 0.
        let o = [10.0, 10.0];
        let h = [10.0, 10.0];
        let l = [10.0, 10.0];
        let c = [10.0, 10.0];
        let s = asi(&o, &h, &l, &c, AsiParams::limit_3()).unwrap();
        assert_eq!(s.si[1], Some(0.0));
        assert_eq!(s.asi[1], Some(0.0));
    }

    #[test]
    fn rejects_non_positive_limit() {
        assert!(AsiState::new(AsiParams::new(0.0)).is_err());
    }

    #[test]
    fn state_parity() {
        let o = [10.0, 10.4, 10.1, 10.8, 10.6];
        let h = [10.3, 10.7, 10.5, 11.0, 10.9];
        let l = [9.8, 10.1, 9.9, 10.4, 10.3];
        let c = [10.2, 10.5, 10.2, 10.9, 10.5];
        let p = AsiParams::limit_3();
        let batch = asi(&o, &h, &l, &c, p).unwrap();
        let mut st = AsiState::new(p).unwrap();
        let streamed = st.push_bars(&o, &h, &l, &c).unwrap();
        for i in 0..c.len() {
            assert_eq!(batch.si[i], streamed[i].si);
            assert_eq!(batch.asi[i], Some(streamed[i].asi));
        }
    }
}
