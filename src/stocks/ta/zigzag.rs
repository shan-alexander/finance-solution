//! # ZigZag
//!
//! Swing filter on high/low. A pivot is confirmed when price reverses by
//! `deviation` percent from the running extreme. The last swing stays
//! **unconfirmed** until a later reversal.
//!
//! Default **5%**. High and low must be strictly positive.
//!
//! Series length equals the input. Non-pivot bars are `None`. Confirmed pivots
//! keep their high (swing high) or low (swing low). The latest unconfirmed
//! extreme is written on its own bar so the live leg is visible.
//!
//! ```
//! use finance_solution::stocks::ta::{zigzag, ZigZagParams};
//! // Rise, then a >5% drop from the high confirms a swing high.
//! let high = [10.0, 11.0, 12.0, 12.5, 12.2, 11.0];
//! let low  = [ 9.5, 10.5, 11.5, 12.0, 11.4, 10.4];
//! let s = zigzag(&high, &low, ZigZagParams::percent_5()).unwrap();
//! assert!(s.pivots.iter().any(|p| p.is_some()));
//! ```

use crate::stocks::ta::common::{opt_cell, require_same_len, validate_series};
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::{columns_with_strings, print_table_locale_opt};

/// ZigZag deviation in percent (`5.0` = 5%).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZigZagParams {
    pub deviation: f64,
}

impl ZigZagParams {
    pub const fn new(deviation: f64) -> Self {
        Self { deviation }
    }

    pub const fn percent_5() -> Self {
        Self { deviation: 5.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidatedZigZag {
    params: ZigZagParams,
}

impl ValidatedZigZag {
    pub fn new(params: ZigZagParams) -> FinanceResult<Self> {
        require_finite("deviation", params.deviation)?;
        if params.deviation <= 0.0 {
            return Err(FinanceError::Unsolvable {
                message: "ZigZag deviation must be positive",
            });
        }
        Ok(Self { params })
    }

    pub fn params(self) -> ZigZagParams {
        self.params
    }

    pub fn compute(self, high: &[f64], low: &[f64]) -> FinanceResult<ZigZagSeries> {
        zigzag_validated(high, low, self)
    }
}

/// Pivot kind at a ZigZag vertex.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZigZagPivot {
    High,
    Low,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ZigZagSeries {
    /// Pivot price on vertex bars; otherwise `None`.
    pub pivots: Vec<Option<f64>>,
    pub kind: Vec<Option<ZigZagPivot>>,
    /// `true` on confirmed vertices. The latest extreme is unconfirmed.
    pub confirmed: Vec<bool>,
    pub params: ZigZagParams,
}

/// One-bar ZigZag output (this bar only; a newly confirmed pivot may sit on an earlier bar).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZigZagBar {
    pub extreme: f64,
    pub kind: ZigZagPivot,
    pub confirmed_this_bar: bool,
}

/// Incremental ZigZag.
#[derive(Clone, Debug)]
pub struct ZigZagState {
    params: ZigZagParams,
    thresh: f64,
    trend: i8,
    bars: usize,
    init_high: f64,
    init_low: f64,
    init_high_i: usize,
    init_low_i: usize,
    extreme: f64,
    extreme_i: usize,
    confirmed: Vec<(usize, f64, ZigZagPivot)>,
    last: Option<ZigZagBar>,
}

impl ZigZagState {
    pub fn new(params: ZigZagParams) -> FinanceResult<Self> {
        let v = ValidatedZigZag::new(params)?;
        Ok(Self {
            params: v.params,
            thresh: v.params.deviation / 100.0,
            trend: 0,
            bars: 0,
            init_high: 0.0,
            init_low: 0.0,
            init_high_i: 0,
            init_low_i: 0,
            extreme: 0.0,
            extreme_i: 0,
            confirmed: Vec::new(),
            last: None,
        })
    }

    pub fn from_history(params: ZigZagParams, high: &[f64], low: &[f64]) -> FinanceResult<Self> {
        let mut s = Self::new(params)?;
        let _ = s.push_bars(high, low)?;
        Ok(s)
    }

    pub fn params(&self) -> ZigZagParams {
        self.params
    }

    pub fn reset(&mut self) {
        self.trend = 0;
        self.bars = 0;
        self.confirmed.clear();
        self.last = None;
    }

    pub fn push(&mut self, high: f64, low: f64) -> FinanceResult<ZigZagBar> {
        require_finite("high", high)?;
        require_finite("low", low)?;
        if high < low {
            return Err(FinanceError::InvalidCashflow {
                message: "high must be >= low for each bar",
            });
        }
        if high <= 0.0 || low <= 0.0 {
            return Err(FinanceError::InvalidPrice {
                field: if low <= 0.0 { "low" } else { "high" },
                value: if low <= 0.0 { low } else { high },
            });
        }
        let i = self.bars;
        self.bars += 1;
        if i == 0 {
            self.init_high = high;
            self.init_low = low;
            self.init_high_i = 0;
            self.init_low_i = 0;
            self.extreme = high;
            self.extreme_i = 0;
            let bar = ZigZagBar {
                extreme: high,
                kind: ZigZagPivot::High,
                confirmed_this_bar: false,
            };
            self.last = Some(bar);
            return Ok(bar);
        }

        let mut confirmed_this_bar = false;
        if self.trend == 0 {
            if high > self.init_high {
                self.init_high = high;
                self.init_high_i = i;
            }
            if low < self.init_low {
                self.init_low = low;
                self.init_low_i = i;
            }
            let down = (self.init_high - low) / self.init_high;
            let up = (high - self.init_low) / self.init_low;
            if down >= self.thresh && down >= up {
                self.confirmed
                    .push((self.init_high_i, self.init_high, ZigZagPivot::High));
                self.trend = -1;
                self.extreme = low;
                self.extreme_i = i;
                confirmed_this_bar = self.init_high_i == i;
            } else if up >= self.thresh {
                self.confirmed
                    .push((self.init_low_i, self.init_low, ZigZagPivot::Low));
                self.trend = 1;
                self.extreme = high;
                self.extreme_i = i;
                confirmed_this_bar = self.init_low_i == i;
            }
        } else if self.trend == 1 {
            if high >= self.extreme {
                self.extreme = high;
                self.extreme_i = i;
            } else if (self.extreme - low) / self.extreme >= self.thresh {
                self.confirmed
                    .push((self.extreme_i, self.extreme, ZigZagPivot::High));
                self.trend = -1;
                self.extreme = low;
                self.extreme_i = i;
            }
        } else if low <= self.extreme {
            self.extreme = low;
            self.extreme_i = i;
        } else if (high - self.extreme) / self.extreme >= self.thresh {
            self.confirmed
                .push((self.extreme_i, self.extreme, ZigZagPivot::Low));
            self.trend = 1;
            self.extreme = high;
            self.extreme_i = i;
        }

        let kind = if self.trend >= 0 {
            ZigZagPivot::High
        } else {
            ZigZagPivot::Low
        };
        let bar = ZigZagBar {
            extreme: self.extreme,
            kind,
            confirmed_this_bar,
        };
        self.last = Some(bar);
        Ok(bar)
    }

    pub fn push_bars(&mut self, high: &[f64], low: &[f64]) -> FinanceResult<Vec<ZigZagBar>> {
        validate_series("high", high)?;
        validate_series("low", low)?;
        require_same_len(high, low, "high/low")?;
        let mut out = Vec::with_capacity(high.len());
        for i in 0..high.len() {
            out.push(self.push(high[i], low[i])?);
        }
        Ok(out)
    }

    pub fn last(&self) -> Option<ZigZagBar> {
        self.last
    }

    /// Rebuild the aligned pivot series after the bars pushed so far.
    pub fn series(&self) -> ZigZagSeries {
        let n = self.bars;
        let mut pivots = vec![None; n];
        let mut kind = vec![None; n];
        let mut confirmed = vec![false; n];
        for &(i, price, k) in &self.confirmed {
            if i < n {
                pivots[i] = Some(price);
                kind[i] = Some(k);
                confirmed[i] = true;
            }
        }
        if n > 0 && self.extreme_i < n && !confirmed[self.extreme_i] {
            pivots[self.extreme_i] = Some(self.extreme);
            kind[self.extreme_i] = Some(if self.trend < 0 {
                ZigZagPivot::Low
            } else if self.trend > 0 || self.extreme_i == self.init_high_i {
                ZigZagPivot::High
            } else {
                ZigZagPivot::Low
            });
        }
        ZigZagSeries {
            pivots,
            kind,
            confirmed,
            params: self.params,
        }
    }
}

pub fn zigzag(high: &[f64], low: &[f64], params: ZigZagParams) -> FinanceResult<ZigZagSeries> {
    ValidatedZigZag::new(params)?.compute(high, low)
}

fn zigzag_validated(
    high: &[f64],
    low: &[f64],
    eng: ValidatedZigZag,
) -> FinanceResult<ZigZagSeries> {
    let mut st = ZigZagState::new(eng.params)?;
    let _ = st.push_bars(high, low)?;
    Ok(st.series())
}

#[derive(Clone, Debug)]
pub struct ZigZagSolution {
    series: ZigZagSeries,
    high: Vec<f64>,
    formula: String,
}

impl ZigZagSolution {
    pub fn series(&self) -> &ZigZagSeries {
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
            ("high", "f", true),
            ("pivot", "f", true),
        ]);
        let data = self
            .high
            .iter()
            .enumerate()
            .map(|(i, h)| {
                vec![
                    i.to_string(),
                    h.to_string(),
                    opt_cell(self.series.pivots[i]),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// # Examples
/// ```
/// use finance_solution::stocks::ta::{zigzag_solution, ZigZagParams};
/// let high = [10.0, 11.0, 12.0, 11.0, 10.0];
/// let low = [9.0, 10.0, 11.0, 10.0, 9.0];
/// let sol = zigzag_solution(&high, &low, ZigZagParams::percent_5()).unwrap();
/// assert_eq!(sol.series().pivots.len(), 5);
/// ```
pub fn zigzag_solution(
    high: &[f64],
    low: &[f64],
    params: ZigZagParams,
) -> FinanceResult<ZigZagSolution> {
    let series = zigzag(high, low, params)?;
    Ok(ZigZagSolution {
        series,
        high: high.to_vec(),
        formula: format!(
            "ZigZag: confirm a swing when price reverses {}% from the extreme",
            params.deviation
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirms_swing_high_after_drop() {
        let high = [10.0, 11.0, 12.0, 12.5, 12.2, 11.0];
        let low = [9.5, 10.5, 11.5, 12.0, 11.4, 10.4];
        let s = zigzag(&high, &low, ZigZagParams::percent_5()).unwrap();
        // 12.5 → 11.0 is a 12% drop from the high
        assert_eq!(s.pivots[3], Some(12.5));
        assert_eq!(s.kind[3], Some(ZigZagPivot::High));
        assert!(s.confirmed[3]);
    }

    #[test]
    fn last_leg_unconfirmed() {
        let high = [10.0, 11.0, 12.0, 12.5, 12.2, 11.0];
        let low = [9.5, 10.5, 11.5, 12.0, 11.4, 10.4];
        let s = zigzag(&high, &low, ZigZagParams::percent_5()).unwrap();
        let last_i = s.pivots.iter().rposition(|p| p.is_some()).unwrap();
        assert!(!s.confirmed[last_i] || last_i == 3);
        assert!(s.pivots[last_i].is_some());
    }

    #[test]
    fn non_positive_err() {
        assert!(zigzag(&[1.0, 0.0], &[0.5, -0.1], ZigZagParams::percent_5()).is_err());
    }

    #[test]
    fn batch_matches_state_series() {
        let high = [10.0, 10.4, 11.2, 11.0, 10.1, 9.4, 9.8, 10.6, 11.5, 11.1];
        let low = [9.6, 10.0, 10.7, 10.4, 9.6, 9.0, 9.3, 10.1, 10.9, 10.6];
        let p = ZigZagParams::new(4.0);
        let batch = zigzag(&high, &low, p).unwrap();
        let mut st = ZigZagState::new(p).unwrap();
        let _ = st.push_bars(&high, &low).unwrap();
        let streamed = st.series();
        assert_eq!(batch.pivots, streamed.pivots);
        assert_eq!(batch.kind, streamed.kind);
        assert_eq!(batch.confirmed, streamed.confirmed);
    }
}
