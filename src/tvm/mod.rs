//! Time-value-of-money equations **without** level payments: present value, future value, rate,
//! and periods (simple and continuous compounding, fixed rate or rate schedules).
//!
//! # Error handling (v0.1+)
//!
//! Public entry points return [`crate::FinanceResult`]. Invalid rates (e.g. less than −100% per
//! period), non-finite amounts, and unsolvable sign combinations produce
//! [`crate::FinanceError`] — they do **not** panic.
//!
//! ```
//! use finance_solution::{future_value, FinanceResult};
//!
//! fn demo() -> FinanceResult<f64> {
//!     future_value(0.05, 10, -1_000.0, false)
//! }
//! debug_assert!(demo().is_ok());
//! ```
//!
//! # Compounding
//!
//! Pass [`Compounding::Periodic`] (or `false` via [`From`]) for discrete compounding, or
//! [`Compounding::Continuous`] (or `true`) for continuous compounding.
use crate::*;
use std::fmt::{Display, Error, Formatter};
use std::ops::Deref;

pub mod future_value;
#[doc(inline)]
pub use future_value::*;

pub mod present_value;
#[doc(inline)]
pub use present_value::*;

pub mod periods;
#[doc(inline)]
pub use periods::*;

#[cfg(test)]
mod proptests;
pub mod rate;
#[doc(inline)]
pub use rate::*;

/// How interest compounds in a TVM calculation.
///
/// Prefer this enum over a bare `bool`. For ergonomics, `false` converts to
/// [`Compounding::Periodic`] and `true` to [`Compounding::Continuous`].
///
/// # Examples
/// ```
/// use finance_solution::Compounding;
/// assert_eq!(Compounding::from(false), Compounding::Periodic);
/// assert_eq!(Compounding::from(true), Compounding::Continuous);
/// assert!(Compounding::Continuous.is_continuous());
/// ```
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
#[non_exhaustive]
pub enum Compounding {
    /// Discrete compounding: `fv = pv * (1 + r)^n` (with this crate's sign convention).
    Periodic,
    /// Continuous compounding: `fv = pv * e^(r * n)`.
    Continuous,
}

impl Compounding {
    /// `true` if this is continuous compounding.
    pub fn is_continuous(self) -> bool {
        matches!(self, Compounding::Continuous)
    }

    /// `true` if this is periodic (discrete) compounding.
    pub fn is_periodic(self) -> bool {
        matches!(self, Compounding::Periodic)
    }
}

impl From<bool> for Compounding {
    /// `true` → [`Continuous`](Compounding::Continuous), `false` → [`Periodic`](Compounding::Periodic).
    fn from(continuous: bool) -> Self {
        if continuous {
            Compounding::Continuous
        } else {
            Compounding::Periodic
        }
    }
}

impl From<Compounding> for bool {
    /// `true` if continuous.
    fn from(c: Compounding) -> bool {
        c.is_continuous()
    }
}

/// Enumeration used for the `calculated_field` field in [`TvmSolution`] and schedule solutions to
/// track what was calculated: periodic rate, number of periods, present value, or future value.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum TvmVariable {
    Rate,
    Periods,
    PresentValue,
    FutureValue,
}

#[derive(Clone, Debug)]
pub struct TvmSolution {
    calculated_field: TvmVariable,
    continuous_compounding: bool,
    rate: f64,
    periods: u32,
    fractional_periods: f64,
    present_value: f64,
    future_value: f64,
    formula: String,
    symbolic_formula: String,
}

/// A record of a Time Value of Money calculation where the rate may vary by period.
///
/// It's the result of calling [FutureValueScheduleSolution.tvm_solution](./struct.FutureValueScheduleSolution.html#method.tvm_solution)
/// or [PresentValueScheduleSolution.tvm_solution](./struct.PresentValueScheduleSolution.html#method.tvm_solution)
#[derive(Clone, Debug)]
pub struct TvmScheduleSolution {
    calculated_field: TvmVariable,
    rates: Vec<f64>,
    periods: u32,
    present_value: f64,
    future_value: f64,
}

#[derive(Clone, Debug)]
pub struct TvmSeries(Vec<TvmPeriod>);

/// The value of an investment at the end of a given period, part of a Time Value of Money
/// calculation.
///
/// This is either:
/// * Part of [`TvmSolution`] produced by calling [`rate_solution`], [`periods_solution`],
/// [`present_value_solution`], or [`future_value_solution`].
/// * Part of [`TvmSchedule`] produced by calling [`present_value_schedule`] or
/// [`future_value_schedule`].
#[derive(Clone, Debug)]
pub struct TvmPeriod {
    period: u32,
    rate: f64,
    value: f64,
    formula: String,
    symbolic_formula: String,
}

impl TvmVariable {
    /// Returns true if the variant is TvmVariable::Rate indicating that the periodic rate was
    /// calculated from the number of periods, the present value, and the future value.
    pub fn is_rate(&self) -> bool {
        match self {
            TvmVariable::Rate => true,
            _ => false,
        }
    }

    /// Returns true if the variant is TvmVariable::Periods indicating that the number of periods
    /// was calculated from the periocic rate, the present value, and the future value.
    pub fn is_periods(&self) -> bool {
        match self {
            TvmVariable::Periods => true,
            _ => false,
        }
    }

    /// Returns true if the variant is TvmVariable::PresentValue indicating that the present value
    /// was calculated from one or more periocic rates, the number of periods, and the future value.
    pub fn is_present_value(&self) -> bool {
        match self {
            TvmVariable::PresentValue => true,
            _ => false,
        }
    }

    /// Returns true if the variant is TvmVariable::FutureValue indicating that the future value
    /// was calculated from one or more periocic rates, the number of periods, and the present value.
    pub fn is_future_value(&self) -> bool {
        match self {
            TvmVariable::FutureValue => true,
            _ => false,
        }
    }

    pub(crate) fn table_column_spec(&self, visible: bool) -> (String, String, bool) {
        // Return something like ("period", "i") or ("rate", "r") with the column label and data
        // type needed by a print_table() or similar function.
        let data_type = match self {
            TvmVariable::Periods => "i",
            TvmVariable::Rate => "r",
            _ => "f",
        };
        // We don't do anything with the visible argument except include it in the tuple. This
        // makes the calling code simpler.
        (self.to_string(), data_type.to_string(), visible)
    }
}

impl Display for TvmVariable {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), Error> {
        match self {
            TvmVariable::Rate => write!(f, "Rate"),
            TvmVariable::Periods => write!(f, "Periods"),
            TvmVariable::PresentValue => write!(f, "Present Value"),
            TvmVariable::FutureValue => write!(f, "Future Value"),
        }
    }
}

impl TvmSolution {
    /// Internal constructor — caller must already have validated domain inputs.
    pub(crate) fn new(
        calculated_field: TvmVariable,
        continuous_compounding: bool,
        rate: f64,
        periods: u32,
        present_value: f64,
        future_value: f64,
        formula: &str,
        symbolic_formula: &str,
    ) -> Self {
        debug_assert!(rate.is_finite());
        debug_assert!(present_value.is_finite());
        debug_assert!(future_value.is_finite());
        debug_assert!(!formula.is_empty());
        debug_assert!(!symbolic_formula.is_empty());
        Self::new_fractional_periods(
            calculated_field,
            continuous_compounding,
            rate,
            periods as f64,
            present_value,
            future_value,
            formula,
            symbolic_formula,
        )
    }

    /// Internal constructor — caller must already have validated domain inputs.
    pub(crate) fn new_fractional_periods(
        calculated_field: TvmVariable,
        continuous_compounding: bool,
        rate: f64,
        fractional_periods: f64,
        present_value: f64,
        future_value: f64,
        formula: &str,
        symbolic_formula: &str,
    ) -> Self {
        debug_assert!(rate >= -1.0);
        debug_assert!(fractional_periods >= 0.0);
        debug_assert!(present_value.is_finite());
        debug_assert!(future_value.is_finite());
        debug_assert!(!formula.is_empty());
        debug_assert!(!symbolic_formula.is_empty());
        Self {
            calculated_field,
            continuous_compounding,
            rate,
            periods: round_fractional_periods(fractional_periods),
            fractional_periods,
            present_value,
            future_value,
            formula: formula.to_string(),
            symbolic_formula: symbolic_formula.to_string(),
        }
    }

    /// Calculates the value of an investment after each period.
    ///
    /// # Examples
    /// Calculates the period-by-period details of a future value calculation. Uses
    /// [`future_value_solution`].
    /// ```
    /// // The initial investment is $10,000.12, the interest rate is 1.5% per month, and the
    /// // investment will grow for 24 months using simple compounding.
    /// let solution = finance_solution::future_value_solution(0.015, 24, 10_000.12, false).unwrap();
    ///
    /// // Calculate the value at the end of each period.
    /// let series = solution.series();
    /// dbg!(&series);
    ///
    /// // Confirm that we have one entry for the initial value and one entry for each period.
    /// assert_eq!(25, series.len());
    ///
    /// // Print the period-by-period numbers in a formatted table.
    /// series.print_table();
    ///
    /// // Create a vector with every fourth period.
    /// let filtered_series = series
    ///     .iter()
    ///     .filter(|x| x.period() % 4 == 0)
    ///     .collect::<Vec<_>>();
    /// dbg!(&filtered_series);
    /// assert_eq!(7, filtered_series.len());
    /// ```
    /// Calculate a present value with a fixed rate then examine the period-by-period values. Uses
    /// [`present_value_solution`].
    /// ```
    /// // The interest rate is 7.8% per year, the investment will grow for 10 years using simple
    /// // compounding, and the final value will be 8_112.75.
    /// let solution = finance_solution::present_value_solution(0.078, 10, 8_112.75, false).unwrap();
    ///
    /// // Calculate the value at the end of each period.
    /// let series = solution.series();
    /// dbg!(&series);
    ///
    /// // Confirm that we have one entry for the present value, that is the
    /// // initial value before any interest is applied, and one entry for each
    /// // period.
    /// assert_eq!(11, series.len());
    ///
    /// // Create a reduced vector with every other period not including period 0,
    /// // the initial state.
    /// let filtered_series = series
    ///     .iter()
    ///     .filter(|x| x.period() % 2 == 0 && x.period() != 0)
    ///     .collect::<Vec<_>>();
    /// dbg!(&filtered_series);
    /// assert_eq!(5, filtered_series.len());
    /// ```
    /// Calculate a present value with varying rates then examine the period-by-period values. Uses
    /// [`present_value_schedule`].
    /// ```
    /// // The annual rate varies from -12% to 11%.
    /// let rates = [0.04, 0.07, -0.12, -0.03, 0.11];
    ///
    /// // The value of the investment after applying all of these periodic rates
    /// // will be $100_000.25.
    /// let future_value = 100_000.25;
    ///
    /// // Calculate the present value and keep track of the inputs and the formula
    /// // in a struct.
    /// let solution = finance_solution::present_value_schedule_solution(&rates, future_value).unwrap();
    /// dbg!(&solution);
    ///
    /// // Calculate the value at the end of each period.
    /// let series = solution.series();
    /// dbg!(&series);
    /// // There is one entry for each period and one entry for period 0 containing
    /// // the present value.
    /// assert_eq!(6, series.len());
    ///
    /// // Create a filtered list of periods, only those with a negative rate.
    /// let filtered_series = series
    ///     .iter()
    ///     .filter(|x| x.rate() < 0.0)
    ///     .collect::<Vec<_>>();
    /// dbg!(&filtered_series);
    /// assert_eq!(2, filtered_series.len());
    /// ```
    pub fn series(&self) -> TvmSeries {
        series_internal(
            self.calculated_field.clone(),
            self.continuous_compounding,
            PeriodRates::Uniform {
                rate: self.rate,
                periods: self.periods as usize,
            },
            self.fractional_periods,
            self.present_value,
            self.future_value,
        )
    }

    /// Returns a period-by-period [`TvmSeries`] when the solution's period count is at most
    /// `max_periods` and the series allocation succeeds.
    ///
    /// Unlike [`TvmSolution::series`], which allocates unconditionally and can abort the process
    /// on extreme period counts such as `u32::MAX`, this method enforces an explicit upper bound
    /// and uses fallible allocation so callers can reject oversized schedules safely.
    ///
    /// # Arguments
    /// * `max_periods` - Maximum number of periods allowed to materialize (the returned series
    ///   contains `periods + 1` entries, including period `0`).
    ///
    /// # Errors
    /// Returns [`FinanceError::InvalidPeriod`] if `self.periods > max_periods`, if `periods + 1`
    /// overflows `usize`, or if reserving memory for the series fails.
    ///
    /// # Examples
    /// ```
    /// use finance_solution::{future_value_solution, FinanceError};
    ///
    /// let solution = future_value_solution(0.05, 3, -1_000.0, false).unwrap();
    /// let series = solution.series_checked(100).unwrap();
    /// assert_eq!(series.len(), 4);
    ///
    /// let huge = future_value_solution(0.0, u32::MAX, -1_000.0, false).unwrap();
    /// assert!(matches!(
    ///     huge.series_checked(10_000),
    ///     Err(FinanceError::InvalidPeriod { .. })
    /// ));
    /// ```
    pub fn series_checked(&self, max_periods: u32) -> FinanceResult<TvmSeries> {
        if self.periods > max_periods {
            return Err(FinanceError::InvalidPeriod {
                period: max_periods,
                periods: self.periods,
                message: "period count exceeds max_periods for series materialization",
            });
        }
        series_internal_checked(
            self.calculated_field.clone(),
            self.continuous_compounding,
            PeriodRates::Uniform {
                rate: self.rate,
                periods: self.periods as usize,
            },
            self.fractional_periods,
            self.present_value,
            self.future_value,
            max_periods,
        )
    }

    /// Prints a formatted table with the period-by-period details of a time-value-of-money
    /// calculation.
    ///
    /// Money amounts are rounded to four decimal places, rates to six places, and numbers are
    /// formatted similar to Rust constants such as "10_000.0322". For more control over formatting
    /// use [`TvmSolution::print_series_table_locale'].
    ///
    /// # Examples
    /// ```
    /// finance_solution::future_value_solution(0.045, 5, 10_000, false).unwrap()
    ///     .print_series_table();
    /// ```
    /// Output:
    /// ```text
    /// period      rate        value
    /// ------  --------  -----------
    ///      0  0.000000  10_000.0000
    ///      1  0.045000  10_450.0000
    ///      2  0.045000  10_920.2500
    ///      3  0.045000  11_411.6612
    ///      4  0.045000  11_925.1860
    ///      5  0.045000  12_461.8194
    /// ```
    pub fn print_series_table(&self) {
        self.series().print_table();
    }

    /// Prints a formatted table with the period-by-period details of a time-value-of-money
    /// calculation.
    ///
    /// For a simpler function that doesn't require a locale use
    /// [`TvmSolution::print_series_table'].
    ///
    /// # Arguments
    /// * `locale` - A locale constant from the `num-format` crate such as `Locale::en` for English
    /// or `Locale::vi` for Vietnamese. The locale determines the thousands separator and decimal
    /// separator.
    /// * `precision` - The number of decimal places for money amounts. Rates will appear with at
    /// least six places regardless of this argument.
    ///
    /// # Examples
    /// ```
    /// // English formatting with "," for the thousands separator and "." for the decimal
    /// // separator.
    /// let locale = num_format::Locale::en;
    ///
    /// // Show money amounts to two decimal places.
    /// let precision = 2;
    ///
    /// finance_solution::future_value_solution(0.11, 4, 5_000, false).unwrap()
    ///     .print_series_table_locale(&locale, precision);
    /// ```
    /// Output:
    /// ```text
    /// period      rate     value
    /// ------  --------  --------
    ///      0  0.000000  5,000.00
    ///      1  0.110000  5,550.00
    ///      2  0.110000  6,160.50
    ///      3  0.110000  6,838.16
    ///      4  0.110000  7,590.35
    /// ```
    pub fn print_series_table_locale(&self, locale: &num_format::Locale, precision: usize) {
        self.series().print_table_locale(locale, precision);
    }

    /// Returns a variant of [`TvmVariable`] showing which value was calculated, either the periodic
    /// rate, number of periods, present value, or future value. To test for the enum variant use
    /// functions like `TvmVariable::is_rate`.
    ///
    /// # Examples
    /// ```
    /// // Calculate the future value of $25,000 that grows at 5% for 12 yeors.
    /// let solution = finance_solution::future_value_solution(0.05, 12, 25_000, false).unwrap();
    /// debug_assert!(solution.calculated_field().is_future_value());
    /// ```
    pub fn calculated_field(&self) -> &TvmVariable {
        &self.calculated_field
    }

    /// Returns true if the value is compounded continuously rather than period-by-period.
    pub fn continuous_compounding(&self) -> bool {
        self.continuous_compounding
    }

    /// Returns the periodic rate which is a calculated value if this `TvmSolution` struct is the
    /// result of a call to [`rate_solution`] and otherwise is one of the input values.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Returns the number of periods as a whole number. This is a calculated value if this
    /// `TvmSolution` struct is the result of a call to [`periods_solution`] and otherwise it's
    /// one of the input values. If the value was calculated the true result may not have been a
    /// whole number so this is that number rounded away from zero.
    pub fn periods(&self) -> u32 {
        self.periods
    }

    /// Returns the number of periods as a floating point number. This is a calculated value if this
    /// `TvmSolution` struct is the result of a call to [`periods_solution`] and otherwise it's
    /// one of the input values.
    pub fn fractional_periods(&self) -> f64 {
        self.fractional_periods
    }

    /// Returns the present value which is a calculated value if this `TvmSolution` struct is the
    /// result of a call to [`present_value_solution`] and otherwise is one of the input values.
    pub fn present_value(&self) -> f64 {
        self.present_value
    }

    /// Returns the future value which is a calculated value if this `TvmSolution` struct is the
    /// result of a call to [`future_value_solution`] and otherwise is one of the input values.
    pub fn future_value(&self) -> f64 {
        self.future_value
    }

    /// Returns a text version of the formula used to calculate the result which may have been the
    /// periodic rate, number of periods, present value, or future value depending on which function
    /// was called. The formula includes the actual values rather than variable names. For the
    /// formula with variables such as r for rate call [symbolic_formula](./struct.TvmSolution.html#method.symbolic_formula).
    pub fn formula(&self) -> &str {
        &self.formula
    }

    /// Returns a text version of the formula used to calculate the result which may have been the
    /// periodic rate, number of periods, present value, or future value depending on which function
    /// was called. The formula uses variables such as n for the number of periods. For the formula
    /// with the actual values rather than variables call [formula](./struct.TvmSolution.html#method.formula).
    pub fn symbolic_formula(&self) -> &str {
        &self.symbolic_formula
    }

    pub fn rate_solution(
        &self,
        continuous_compounding: bool,
        compounding_periods: Option<u32>,
    ) -> crate::FinanceResult<TvmSolution> {
        let periods = compounding_periods.unwrap_or(self.periods);
        rate_solution_internal(
            periods,
            self.present_value,
            self.future_value,
            continuous_compounding,
        )
    }

    pub fn periods_solution(
        &self,
        continuous_compounding: bool,
    ) -> crate::FinanceResult<TvmSolution> {
        periods_solution_internal(
            self.rate,
            self.present_value,
            self.future_value,
            continuous_compounding,
        )
    }

    /// Calculates the present value of this solution's future value.
    ///
    /// If `compounding_periods` is `Some`, the calculation uses that number of periods and
    /// scales the stored rate accordingly. Otherwise it uses the stored rate and periods.
    ///
    /// # Errors
    /// Returns [`FinanceError::InvalidRate`] if the rate is less than `-1.0`, or if it is exactly
    /// `-1.0` with periodic compounding and a positive number of periods.
    /// Returns [`FinanceError::ZeroValue`] if the future value is zero, and
    /// [`FinanceError::NonFinite`] for non-finite inputs or results.
    ///
    /// # Examples
    /// ```
    /// use finance_solution::{future_value_solution, FinanceError};
    ///
    /// let solution = future_value_solution(-1.0, 2, -1000.0, true).unwrap();
    /// assert!(solution.present_value_solution(true, None).is_ok());
    ///
    /// // The same rate under periodic compounding wipes out the entire value.
    /// let err = solution.present_value_solution(false, None).unwrap_err();
    /// assert_eq!(err, FinanceError::InvalidRate { rate: -1.0 });
    /// ```
    pub fn present_value_solution(
        &self,
        continuous_compounding: bool,
        compounding_periods: Option<u32>,
    ) -> crate::FinanceResult<TvmSolution> {
        let (rate, periods) = match compounding_periods {
            Some(periods) => (
                (self.rate * self.fractional_periods) / periods as f64,
                periods as f64,
            ),
            None => (self.rate, self.fractional_periods),
        };
        present_value_solution_internal(rate, periods, self.future_value, continuous_compounding)
    }

    pub fn future_value_solution(
        &self,
        continuous_compounding: bool,
        compounding_periods: Option<u32>,
    ) -> crate::FinanceResult<TvmSolution> {
        let (rate, periods) = match compounding_periods {
            Some(periods) => (
                (self.rate * self.fractional_periods) / periods as f64,
                periods as f64,
            ),
            None => (self.rate, self.fractional_periods),
        };
        future_value_solution_internal(rate, periods, self.present_value, continuous_compounding)
    }

    /// Returns a struct with a set of what-if scenarios for the present value needed with a variety
    /// of compounding periods.
    ///
    /// # Arguments
    /// * `compounding_periods` - The compounding periods to include in the scenarios. The result
    /// will have a computed present value for each compounding period in this list.
    /// * `include_continuous_compounding` - If true, adds one scenario at the end of the results
    /// with continuous compounding instead of a given number of compounding periods.
    ///
    /// # Examples
    /// For a more detailed example with a related function see
    /// [future_value_vary_compounding_periods](./struct.TVMoneySolution.html#method.future_value_vary_compounding_periods)
    /// ```
    /// // Calculate the future value of an investment that starts at $83.33 and grows 20% in one
    /// // year using simple compounding. Note that we're going to examine how the present value
    /// // varies by the number of compounding periods but we're starting with a future value
    /// // calculation. It would have been fine to start with a rate, periods, or present value
    /// // calculation as well. It just depends on what information we have to work with.
    /// let solution = finance_solution::future_value_solution(0.20, 1, -83.333, false).unwrap();
    /// dbg!(&solution);
    ///
    /// // The present value of $83.33 gives us a future value of about $100.00.
    /// finance_solution::assert_rounded_2!(100.00, solution.future_value());
    ///
    /// // We'll experiment with compounding annually, quarterly, monthly, weekly, and daily.
    /// let compounding_periods = [1, 4, 12, 52, 365];
    ///
    /// // Add a final scenario with continuous compounding.
    /// let include_continuous_compounding = true;
    ///
    /// // Compile a list of the present values needed to arrive at the calculated future value of $100
    /// // each of the above compounding periods as well a continous compounding.
    /// let scenarios = solution.present_value_vary_compounding_periods(&compounding_periods, include_continuous_compounding);
    /// dbg!(&scenarios);
    ///
    /// // Print the results in a formatted table.
    /// scenarios.print_table();
    ///
    /// ```
    /// Output from the last line:
    /// ```text
    /// Periods  Present Value
    /// -------  -------------
    ///       1        83.3330
    ///       4        82.2699
    ///      12        82.0078
    ///      52        81.9042
    ///     365        81.8772
    ///     inf        81.8727
    /// ```
    /// As we compound the interest more frequently we need a slightly smaller initial value to
    /// reach the same final value of $100 in one year. With more frequent compounding the required
    /// initial value approaches $81.87, the present value needed with continuous compounding.
    ///
    /// If we plot this using between 1 and 12 compounding periods it's clear that the required
    /// present value drops sharply if we go from compounding annually to compounding semiannually
    /// or quarterly but then is affected less and less as we compound more frequently:
    ///
    /// <img src="http://i.upmath.me/svg/%24%24%5Cbegin%7Btikzpicture%7D%5Bscale%3D1.0544%5D%0A%5Cbegin%7Baxis%7D%5Baxis%20line%20style%3Dgray%2C%0A%09samples%3D12%2C%0A%09width%3D9.0cm%2Cheight%3D6.4cm%2C%0A%09xmin%3D0%2C%20xmax%3D12%2C%0A%09ymin%3D80.5%2C%20ymax%3D84.5%2C%0A%09restrict%20y%20to%20domain%3D0%3A1000%2C%0A%09ytick%3D%7B81%2C%2082%2C%2083%2C%2084%7D%2C%0A%09xtick%3D%7B1%2C2%2C3%2C4%2C5%2C6%2C7%2C8%2C9%2C10%2C11%2C12%7D%2C%0A%09axis%20x%20line%3Dcenter%2C%0A%09axis%20y%20line%3Dcenter%2C%0A%09xlabel%3D%24n%24%2Cylabel%3D%24pv%24%5D%0A%5Caddplot%5Bblue%2Cdomain%3D1%3A12%2Csemithick%2C%20only%20marks%5D%7B100%2F((1%2B(0.2%2Fx))%5Ex)%7D%3B%0A%5Caddplot%5Bblack%2Cdomain%3D1%3A12%2C%20thick%5D%7B100%2F(e%5E(0.2))%7D%3B%0A%5Caddplot%5B%5D%20coordinates%20%7B(2.3%2C81.53)%7D%20node%7B%24pv%3D%7B100%20%5Cover%20e%5E%7B0.2%7D%7D%24%7D%3B%0A%5Caddplot%5Bblue%5D%20coordinates%20%7B(4.5%2C82.8)%7D%20node%7B%24pv%3D%7B100%20%5Cover%20(1%2B%7B0.2%20%5Cover%20n%7D)%5En%7D%24%7D%3B%0A%5Cpath%20(axis%20cs%3A0%2C83)%20node%20%5Banchor%3Dnorth%20west%2Cyshift%3D-0.07cm%5D%3B%0A%5Cend%7Baxis%7D%0A%5Cend%7Btikzpicture%7D%24%24" />
    /// # Panics
    /// Panics if any requested scenario fails, for example when a compounding period is `0` or a
    /// rescaled rate is out of range. Use [`TvmSolution::present_value_vary_compounding_periods_checked`] to receive these failures
    /// as errors.
    ///
    pub fn present_value_vary_compounding_periods(
        &self,
        compounding_periods: &[u32],
        include_continuous_compounding: bool,
    ) -> ScenarioList {
        self.present_value_vary_compounding_periods_checked(
            compounding_periods,
            include_continuous_compounding,
        )
        .expect("validated TvmSolution inputs")
    }

    /// Returns the same present-value scenarios as
    /// [`TvmSolution::present_value_vary_compounding_periods`], or the first discounting error.
    ///
    /// The stored total rate is `self.rate() * self.fractional_periods()`. For each entry `n` in
    /// `compounding_periods`, this method discounts [`TvmSolution::future_value`] over `n` periods
    /// at the periodic rate `total rate / n`, using discrete compounding. Results keep
    /// the input order, including duplicate entries. An empty list returns an empty
    /// [`ScenarioList`], unless a continuous scenario is requested.
    ///
    /// The original solution being valid does not guarantee that every rescaled scenario is valid.
    /// Unlike the original method, which panics in that case, this method returns the error and
    /// never returns a partial list.
    ///
    /// # Arguments
    /// * `compounding_periods` - The compounding periods to include, in the order they should
    ///   appear. Each must be nonzero.
    /// * `include_continuous_compounding` - If `true`, appends a final continuously compounded
    ///   scenario whose input is recorded as `f64::INFINITY`.
    ///
    /// # Errors
    /// Returns the first error from [`present_value`](./fn.present_value.html), checking `compounding_periods` in order and
    /// then the optional continuous scenario:
    /// * [`FinanceError::NonFinite`] if a rescaled rate is NaN or infinite (which occurs when a
    ///   compounding period is `0`), or if the discounted present value is not finite.
    /// * [`FinanceError::InvalidRate`] if a rescaled rate is outside the allowed domain, for
    ///   example less than `-1.0`.
    /// * [`FinanceError::ZeroValue`] if the future value is zero and at least one
    ///   scenario is evaluated.
    ///
    /// # Examples
    /// ```
    /// use finance_solution::{future_value_solution, present_value, FinanceError, FinanceResult};
    ///
    /// # fn main() -> FinanceResult<()> {
    /// let solution = future_value_solution(0.20, 1, -100.0, false)?;
    /// let scenarios = solution.present_value_vary_compounding_periods_checked(&[1, 12], true)?;
    /// assert_eq!(scenarios.entries.len(), 3);
    /// assert_eq!(scenarios.entries[0].input, 1.0);
    /// assert!((scenarios.entries[0].output + 100.0).abs() < 1e-10);
    /// assert_eq!(scenarios.entries[1].output, present_value(0.20 / 12.0, 12, solution.future_value(), false)?);
    /// assert_eq!(scenarios.entries[2].input, f64::INFINITY);
    ///
    /// // Losing 50% in each of four periods is valid, but consolidating it into one period
    /// // produces a rescaled rate of -200%, which cannot be used for discounting.
    /// let declining = future_value_solution(-0.5, 4, -1000.0, false)?;
    /// assert_eq!(
    ///     declining.present_value_vary_compounding_periods_checked(&[4, 1], false).unwrap_err(),
    ///     FinanceError::InvalidRate { rate: -2.0 }
    /// );
    ///
    /// // Zero compounding periods divide by zero.
    /// assert!(matches!(
    ///     solution.present_value_vary_compounding_periods_checked(&[0], false),
    ///     Err(FinanceError::NonFinite { field: "rate", .. })
    /// ));
    /// # Ok(())
    /// # }
    /// ```
    pub fn present_value_vary_compounding_periods_checked(
        &self,
        compounding_periods: &[u32],
        include_continuous_compounding: bool,
    ) -> FinanceResult<ScenarioList> {
        let rate_for_single_period = self.rate * self.fractional_periods;
        let amount = self.future_value;
        let mut entries = Vec::with_capacity(
            compounding_periods.len() + usize::from(include_continuous_compounding),
        );
        for &periods in compounding_periods {
            let periods = periods as f64;
            // n-period rows are discrete; continuous is a separate entry.
            let value =
                present_value_internal(rate_for_single_period / periods, periods, amount, false)?;
            entries.push((periods, value));
        }
        if include_continuous_compounding {
            let value = present_value_internal(rate_for_single_period, 1.0, amount, true)?;
            entries.push((f64::INFINITY, value));
        }

        let setup = format!(
            "Compare present values with different compounding periods where the rate is {} and the future value is {}.",
            format_rate(rate_for_single_period),
            format_float(amount)
        );
        Ok(ScenarioList::new(
            setup,
            TvmVariable::Periods,
            TvmVariable::PresentValue,
            entries,
        ))
    }

    /// Returns a struct with a set of what-if scenarios for the future value of an investment given
    /// a variety of compounding periods.
    ///
    /// # Arguments
    /// * `compounding_periods` - The compounding periods to include in the scenarios. The result
    /// will have a computed future value for each compounding period in this list.
    /// * `include_continuous_compounding` - If true, adds one scenario at the end of the results
    /// with continuous compounding instead of a given number of compounding periods.
    ///
    /// # Examples
    /// ```
    /// // The interest rate is 5% per quarter.
    /// let rate = 0.05;
    ///
    /// // The interest will be applied once per quarter for one year.
    /// let periods = 4;
    ///
    /// // The starting value is $100.00.
    /// let present_value = 100;
    ///
    /// let continuous_compounding = false;
    ///
    /// let solution = finance_solution::future_value_solution(rate, periods, present_value, continuous_compounding).unwrap();
    /// dbg!(&solution);
    ///
    /// // We'll experiment with compounding annually, quarterly, monthly, weekly, and daily.
    /// let compounding_periods = [1, 4, 12, 52, 365];
    ///
    /// // Add a final scenario with continuous compounding.
    /// let include_continuous_compounding = true;
    ///
    /// // Compile a list of the future values with each of the above compounding periods as well as
    /// // continous compounding.
    /// let scenarios = solution.future_value_vary_compounding_periods(&compounding_periods, include_continuous_compounding);
    /// // The description in the `setup` field states that the rate is 20% since that's 5% times the
    /// // number of periods in the original calculation. The final entry has `input: inf` indicating
    /// // that we used continuous compounding.
    /// dbg!(&scenarios);
    ///
    /// // Print the results in a formatted table.
    /// scenarios.print_table();
    /// ```
    /// Output:
    /// ```text
    /// &solution = FutureValueSolution {
    ///     tvm_solution: TvmSolution {
    ///     calculated_field: FutureValue,
    ///     continuous_compounding: false,
    ///     rate: 0.05,
    ///     periods: 4,
    ///     fractional_periods: 4.0,
    ///     present_value: 100.0,
    ///     future_value: 121.55062500000003,
    ///     formula: "121.5506 = 100.0000 * (1.050000 ^ 4)",
    ///     symbolic_formula: "fv = pv * (1 + r)^n",
    /// },
    ///
    /// &scenarios = ScenarioList {
    ///     setup: "Compare future values with different compounding periods where the rate is 0.200000 and the present value is 100.0000.",
    ///     input_variable: Periods,
    ///     output_variable: FutureValue,
    ///     entries: [
    ///         { input: 1, output: 120.0000 },
    ///         { input: 4, output: 121.5506 },
    ///         { input: 12, output: 121.9391 },
    ///         { input: 52, output: 122.0934 },
    ///         { input: 365, output: 122.1336 },
    ///         { input: inf, output: 122.1403 },
    ///     ],
    /// }
    ///
    /// Periods  Future Value
    /// -------  ------------
    ///       1      120.0000
    ///       4      121.5506
    ///      12      121.9391
    ///      52      122.0934
    ///     365      122.1336
    ///     inf      122.1403
    /// ```
    /// With the same interest rate and overall time period, an amount grows faster if we compound
    /// the interest more frequently. As the number of compounding periods grows the future value
    /// approaches the limit of $122.14 that we get with continuous compounding.
    ///
    /// As a chart it looks like this, here using only 1 through 12
    /// compounding periods for clarity:
    ///
    /// <img src="http://i.upmath.me/svg/%24%24%5Cbegin%7Btikzpicture%7D%5Bscale%3D1.0544%5D%5Csmall%0A%5Cbegin%7Baxis%7D%5Baxis%20line%20style%3Dgray%2C%0A%09samples%3D12%2C%0A%09width%3D9.0cm%2Cheight%3D6.4cm%2C%0A%09xmin%3D0%2C%20xmax%3D12%2C%0A%09ymin%3D119%2C%20ymax%3D123%2C%0A%09restrict%20y%20to%20domain%3D0%3A1000%2C%0A%09ytick%3D%7B120%2C%20121%2C%20122%7D%2C%0A%09xtick%3D%7B1%2C2%2C3%2C4%2C5%2C6%2C7%2C8%2C9%2C10%2C11%2C12%7D%2C%0A%09axis%20x%20line%3Dcenter%2C%0A%09axis%20y%20line%3Dcenter%2C%0A%09xlabel%3D%24n%24%2Cylabel%3D%24fv%24%5D%0A%5Caddplot%5Bblue%2Cdomain%3D1%3A12%2Cthick%2C%20only%20marks%5D%7B100*((1%2B(0.2%2Fx))%5Ex)%7D%3B%0A%5Caddplot%5Bblack%2Cdomain%3D1%3A12%2Cthick%5D%7B100*(e%5E(0.2))%7D%3B%0A%5Caddplot%5B%5D%20coordinates%20%7B(2.5%2C122.4)%7D%20node%7B%24fv%3D100e%5E%7B0.2%7D%24%7D%3B%0A%5Caddplot%5Bblue%5D%20coordinates%20%7B(4.8%2C120.7)%7D%20node%7B%24fv%3D100(1%2B%7B0.2%20%5Cover%20n%7D)%5En%24%7D%3B%0A%5Cpath%20(axis%20cs%3A0%2C122)%20node%20%5Banchor%3Dnorth%20west%2Cyshift%3D-0.07cm%5D%3B%0A%5Cend%7Baxis%7D%0A%5Cend%7Btikzpicture%7D%24%24" />
    /// # Panics
    /// Panics if any requested scenario fails, for example when a compounding period is `0` or a
    /// rescaled rate is out of range. Use [`TvmSolution::future_value_vary_compounding_periods_checked`] to receive these failures
    /// as errors.
    ///
    pub fn future_value_vary_compounding_periods(
        &self,
        compounding_periods: &[u32],
        include_continuous_compounding: bool,
    ) -> ScenarioList {
        self.future_value_vary_compounding_periods_checked(
            compounding_periods,
            include_continuous_compounding,
        )
        .expect("validated TvmSolution inputs")
    }

    /// Returns the same future-value scenarios as
    /// [`TvmSolution::future_value_vary_compounding_periods`], or the first compounding error.
    ///
    /// The stored total rate is `self.rate() * self.fractional_periods()`. For each entry `n` in
    /// `compounding_periods`, this method grows [`TvmSolution::present_value`] over `n` periods
    /// at the periodic rate `total rate / n`, using discrete compounding. Results keep
    /// the input order, including duplicate entries. An empty list returns an empty
    /// [`ScenarioList`], unless a continuous scenario is requested.
    ///
    /// Unlike the original method, which panics when a rescaled scenario fails, this method
    /// returns the error and never returns a partial list.
    ///
    /// # Arguments
    /// * `compounding_periods` - The compounding periods to include, in the order they should
    ///   appear. Each must be nonzero.
    /// * `include_continuous_compounding` - If `true`, appends a final continuously compounded
    ///   scenario whose input is recorded as `f64::INFINITY`.
    ///
    /// # Errors
    /// Returns the first error from [`future_value`](./fn.future_value.html), checking `compounding_periods` in order and
    /// then the optional continuous scenario:
    /// * [`FinanceError::NonFinite`] if a rescaled rate is NaN or infinite (which occurs when a
    ///   compounding period is `0`), or if the compounded future value is not finite.
    /// * [`FinanceError::InvalidRate`] if a rescaled rate is less than `-1.0`.
    ///
    /// # Examples
    /// ```
    /// use finance_solution::{future_value_solution, FinanceError, FinanceResult};
    ///
    /// # fn main() -> FinanceResult<()> {
    /// let solution = future_value_solution(0.05, 4, -100.0, false)?;
    /// let scenarios = solution.future_value_vary_compounding_periods_checked(&[1, 4], true)?;
    /// assert_eq!(scenarios.entries.len(), 3);
    /// assert!((scenarios.entries[0].output - 120.0).abs() < 1e-10);
    /// assert_eq!(scenarios.entries[2].input, f64::INFINITY);
    ///
    /// // The periodic future value is finite, but the continuous scenario overflows.
    /// let high = future_value_solution(100.0, 10, -1000.0, false)?;
    /// assert!(high.future_value_vary_compounding_periods_checked(&[10], false).is_ok());
    /// assert!(matches!(
    ///     high.future_value_vary_compounding_periods_checked(&[10], true),
    ///     Err(FinanceError::NonFinite { field: "future_value", .. })
    /// ));
    /// # Ok(())
    /// # }
    /// ```
    pub fn future_value_vary_compounding_periods_checked(
        &self,
        compounding_periods: &[u32],
        include_continuous_compounding: bool,
    ) -> FinanceResult<ScenarioList> {
        let rate_for_single_period = self.rate * self.fractional_periods;
        let amount = self.present_value;
        let mut entries = Vec::with_capacity(
            compounding_periods.len() + usize::from(include_continuous_compounding),
        );
        for &periods in compounding_periods {
            let periods = periods as f64;
            // n-period rows are discrete; continuous is a separate entry.
            let value =
                future_value_internal(rate_for_single_period / periods, periods, amount, false)?;
            entries.push((periods, value));
        }
        if include_continuous_compounding {
            let value = future_value_internal(rate_for_single_period, 1.0, amount, true)?;
            entries.push((f64::INFINITY, value));
        }

        let setup = format!(
            "Compare future values with different compounding periods where the rate is {} and the present value is {}.",
            format_rate(rate_for_single_period),
            format_float(amount)
        );
        Ok(ScenarioList::new(
            setup,
            TvmVariable::Periods,
            TvmVariable::FutureValue,
            entries,
        ))
    }

    pub fn print_ab_comparison(&self, other: &TvmSolution) {
        self.print_ab_comparison_locale_opt(other, None, None);
    }

    pub fn print_ab_comparison_locale(
        &self,
        other: &TvmSolution,
        locale: &num_format::Locale,
        precision: usize,
    ) {
        self.print_ab_comparison_locale_opt(other, Some(locale), Some(precision));
    }

    fn print_ab_comparison_locale_opt(
        &self,
        other: &TvmSolution,
        locale: Option<&num_format::Locale>,
        precision: Option<usize>,
    ) {
        println!();
        print_ab_comparison_values_string(
            "calculated_field",
            &self.calculated_field.to_string(),
            &other.calculated_field.to_string(),
        );
        print_ab_comparison_values_bool(
            "continuous_compounding",
            self.continuous_compounding,
            other.continuous_compounding,
        );
        print_ab_comparison_values_rate("rate", self.rate, other.rate, locale, precision);
        print_ab_comparison_values_int(
            "periods",
            self.periods as i128,
            other.periods as i128,
            locale,
        );
        if self.calculated_field.is_periods() {
            print_ab_comparison_values_float(
                "fractional_periods",
                self.fractional_periods,
                other.fractional_periods,
                locale,
                precision,
            );
        }
        print_ab_comparison_values_float(
            "present_value",
            self.present_value,
            other.present_value,
            locale,
            precision,
        );
        print_ab_comparison_values_float(
            "future_value",
            self.future_value,
            other.future_value,
            locale,
            precision,
        );
        print_ab_comparison_values_string("formula", &self.formula, &other.formula);
        print_ab_comparison_values_string(
            "symbolic_formula",
            &self.symbolic_formula,
            &other.symbolic_formula,
        );

        self.series()
            .print_ab_comparison_locale_opt(&other.series(), locale, precision);
    }

    /// Debug-only self-check after public constructors have validated inputs.
    #[allow(dead_code)]
    pub(crate) fn invariant(&self) {
        debug_assert!(self.rate.is_finite());
        debug_assert!(self.fractional_periods.is_finite());
        debug_assert_eq!(
            self.periods,
            round_fractional_periods(self.fractional_periods)
        );
        debug_assert!(self.present_value.is_finite());
        debug_assert!(self.future_value.is_finite());
        debug_assert!(!self.formula.is_empty());
        debug_assert!(!self.symbolic_formula.is_empty());
    }
}

impl PartialEq for TvmSolution {
    fn eq(&self, other: &Self) -> bool {
        self.calculated_field == other.calculated_field
            && self.continuous_compounding == other.continuous_compounding
            && is_approx_equal!(self.rate, other.rate)
            && self.periods == other.periods
            && is_approx_equal!(self.fractional_periods, other.fractional_periods)
            && is_approx_equal!(self.present_value, other.present_value)
            && is_approx_equal!(self.future_value, other.future_value)
            && self.formula == other.formula
            && self.symbolic_formula == other.symbolic_formula
    }
}

impl TvmScheduleSolution {
    /// Internal constructor — public schedule entry points validate rates/money first.
    pub(crate) fn new(
        calculated_field: TvmVariable,
        rates: &[f64],
        present_value: f64,
        future_value: f64,
    ) -> Self {
        debug_assert!(rates.iter().all(|r| r.is_finite()));
        debug_assert!(present_value.is_finite());
        debug_assert!(future_value.is_finite());
        Self {
            calculated_field,
            rates: rates.to_vec(),
            periods: rates.len() as u32,
            present_value,
            future_value,
        }
    }

    /// Returns a variant of [`TvmVariable`] showing which value was calculated, either the present
    /// value or the future value. To test for the enum variant use functions like
    /// `TvmVariable::is_future_value`.
    ///
    /// # Examples
    /// ```
    /// let solution = finance_solution::present_value_schedule_solution(&[0.011, 0.012, 0.009], 75_000).unwrap();
    /// debug_assert!(solution.calculated_field().is_present_value());
    /// ```
    pub fn calculated_field(&self) -> &TvmVariable {
        &self.calculated_field
    }

    /// Returns the periodic rates that were passed to the function.
    pub fn rates(&self) -> &[f64] {
        &self.rates
    }

    /// Returns the number of periods which was derived from the number of rates passed to the
    /// function.
    ///
    /// # Examples
    /// ```
    /// let solution = finance_solution::future_value_schedule_solution(&[0.05, 0.07, 0.05], 100_000).unwrap();
    /// assert_eq!(3, solution.periods());
    /// ```
    pub fn periods(&self) -> u32 {
        self.periods
    }

    /// Returns the present value which is a calculated value if this `TvmSchedule` struct is the
    /// result of a call to [`present_value_schedule_solution`] and otherwise is one of the input
    /// values.
    pub fn present_value(&self) -> f64 {
        self.present_value
    }

    /// Returns the future value which is a calculated value if this `TvmSchedule` struct is the
    /// result of a call to [`future_value_schedule_solution`] and otherwise is one of the input
    /// values.
    pub fn future_value(&self) -> f64 {
        self.future_value
    }

    /// Calculates the value of an investment after each period.
    ///
    /// # Examples
    /// Calculate the period-by-period details of a future value calculation. Uses
    /// [`future_value_solution`].
    /// ```
    /// // The initial investment is $10,000.12, the interest rate is 1.5% per month, and the
    /// // investment will grow for 24 months using simple compounding.
    /// let solution = finance_solution::future_value_solution(0.015, 24, 10_000.12, false).unwrap();
    /// dbg!(&solution);
    ///
    /// // Calculate the period-by-period details.
    /// let series = solution.series();
    /// dbg!(&series);
    ///
    /// // Confirm that we have one entry for the initial value and one entry for each period.
    /// assert_eq!(25, series.len());
    ///
    /// // Print the period-by-period numbers in a formatted table.
    /// series.print_table();
    ///
    /// // Create a vector with every fourth period.
    /// let filtered_series = series
    ///     .iter()
    ///     .filter(|x| x.period() % 4 == 0)
    ///     .collect::<Vec<_>>();
    /// dbg!(&filtered_series);
    /// assert_eq!(7, filtered_series.len());
    /// ```
    pub fn series(&self) -> TvmSeries {
        series_internal(
            self.calculated_field.clone(),
            false,
            PeriodRates::Schedule(&self.rates),
            0.0,
            self.present_value,
            self.future_value,
        )
    }

    /// Returns a period-by-period [`TvmSeries`] when the rate schedule has at most `max_periods`
    /// periods and the series allocation succeeds.
    ///
    /// # Arguments
    /// * `max_periods` - Maximum number of periods allowed to materialize (the returned series
    ///   contains `periods + 1` entries, including period `0`).
    ///
    /// # Errors
    /// Returns [`FinanceError::InvalidPeriod`] if `self.rates.len() > max_periods as usize`, if
    /// `periods + 1` overflows `usize`, or if reserving memory for the series fails.
    ///
    /// # Examples
    /// ```
    /// use finance_solution::{future_value_schedule_solution, FinanceError};
    ///
    /// let solution = future_value_schedule_solution(&[0.04, 0.05, 0.06], -1_000.0).unwrap();
    /// let series = solution.series_checked(10).unwrap();
    /// assert_eq!(series.len(), 4);
    ///
    /// assert!(matches!(
    ///     solution.series_checked(2),
    ///     Err(FinanceError::InvalidPeriod { .. })
    /// ));
    /// ```
    pub fn series_checked(&self, max_periods: u32) -> FinanceResult<TvmSeries> {
        let periods = self.rates.len();
        if periods > max_periods as usize {
            return Err(FinanceError::InvalidPeriod {
                period: max_periods,
                periods: u32::try_from(periods).unwrap_or(u32::MAX),
                message: "period count exceeds max_periods for series materialization",
            });
        }
        series_internal_checked(
            self.calculated_field.clone(),
            false,
            PeriodRates::Schedule(&self.rates),
            0.0,
            self.present_value,
            self.future_value,
            max_periods,
        )
    }

    /// Debug-only self-check after public constructors have validated inputs.
    #[allow(dead_code)]
    pub(crate) fn invariant(&self) {
        debug_assert!(self.rates.iter().all(|r| r.is_finite()));
        debug_assert!(self.present_value.is_finite());
        debug_assert!(self.future_value.is_finite());
    }
}

impl TvmSeries {
    pub(crate) fn new(series: Vec<TvmPeriod>) -> Self {
        Self { 0: series }
    }

    pub fn filter<P>(&self, predicate: P) -> Self
    where
        P: Fn(&&TvmPeriod) -> bool,
    {
        Self {
            0: self.iter().filter(|x| predicate(x)).cloned().collect(),
        }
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
            ("rate", "r", true),
            ("value", "f", true),
        ]);
        let data = self
            .iter()
            .map(|entry| {
                vec![
                    entry.period.to_string(),
                    entry.rate.to_string(),
                    entry.value.to_string(),
                ]
            })
            .collect::<Vec<_>>();
        print_table_locale_opt(&columns, data, locale, precision);
    }

    pub fn print_ab_comparison(&self, other: &TvmSeries) {
        self.print_ab_comparison_locale_opt(other, None, None);
    }

    pub fn print_ab_comparison_locale(
        &self,
        other: &TvmSeries,
        locale: &num_format::Locale,
        precision: usize,
    ) {
        self.print_ab_comparison_locale_opt(other, Some(locale), Some(precision))
    }

    fn print_ab_comparison_locale_opt(
        &self,
        other: &TvmSeries,
        locale: Option<&num_format::Locale>,
        precision: Option<usize>,
    ) {
        let columns = columns_with_strings(&[
            ("period", "i", true),
            ("rate_a", "r", true),
            ("rate_b", "r", true),
            ("value_a", "f", true),
            ("value_b", "f", true),
        ]);
        let mut data = vec![];
        let rows = max(self.len(), other.len());
        for row_index in 0..rows {
            data.push(vec![
                row_index.to_string(),
                self.get(row_index)
                    .map_or("".to_string(), |x| x.rate.to_string()),
                other
                    .get(row_index)
                    .map_or("".to_string(), |x| x.rate.to_string()),
                self.get(row_index)
                    .map_or("".to_string(), |x| x.value.to_string()),
                other
                    .get(row_index)
                    .map_or("".to_string(), |x| x.value.to_string()),
            ]);
        }
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

impl Deref for TvmSeries {
    type Target = [TvmPeriod];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TvmPeriod {
    pub(crate) fn new(
        period: u32,
        rate: f64,
        value: f64,
        formula: &str,
        symbolic_formula: &str,
    ) -> Self {
        debug_assert!(rate.is_finite());
        debug_assert!(value.is_finite());
        debug_assert!(!formula.is_empty());
        debug_assert!(!symbolic_formula.is_empty());
        Self {
            period,
            rate,
            value,
            formula: formula.to_string(),
            symbolic_formula: symbolic_formula.to_string(),
        }
    }

    /// Returns the period number. The first real period is 1 but there's also a period 0 which
    /// shows the starting conditions.
    pub fn period(&self) -> u32 {
        self.period
    }

    /// Returns the periodic rate for the current period. If the containing struct is a
    /// [`TvmSolution`] every period will have the same rate. If it's a [`TvmSchedule`] each period
    /// may have a different rate.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Returns the value of the investment at the end of the current period.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Returns a text version of the formula used to calculate the value for the current period.
    /// The formula includes the actual values rather than variable names. For the formula with
    /// variables such as pv for present value call `symbolic_formula`.
    pub fn formula(&self) -> &str {
        &self.formula
    }

    /// Returns a text version of the formula used to calculate the value for the current period.
    /// The formula includes variables such as r for the rate. For the formula with actual values
    /// rather than variables call `formula`.
    pub fn symbolic_formula(&self) -> &str {
        &self.symbolic_formula
    }
}

/*
impl Debug for TvmPeriod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{ {}, {}, {}, {}, {} }}",
               &format!("period: {}", self.period),
               &format!("rate: {:.6}", self.rate),
               &format!("value: {:.4}", self.value),
               &format!("formula: {:?}", self.formula),
               &format!("symbolic_formula: {:?}", self.symbolic_formula),
        )
    }
}
*/

enum PeriodRates<'a> {
    Uniform { rate: f64, periods: usize },
    Schedule(&'a [f64]),
}

impl PeriodRates<'_> {
    #[inline]
    fn len(&self) -> usize {
        match *self {
            Self::Uniform { periods, .. } => periods,
            Self::Schedule(rates) => rates.len(),
        }
    }

    #[inline]
    fn rate_at(&self, idx: usize) -> f64 {
        match *self {
            Self::Uniform { rate, .. } => rate,
            Self::Schedule(rates) => rates[idx],
        }
    }
}

fn series_internal(
    calculated_field: TvmVariable,
    continuous_compounding: bool,
    rates: PeriodRates<'_>,
    _fractional_periods: f64,
    present_value: f64,
    future_value: f64,
) -> TvmSeries {
    let periods = rates.len();
    let mut series = Vec::with_capacity(periods.saturating_add(1));
    fill_series(
        &mut series,
        calculated_field,
        continuous_compounding,
        rates,
        present_value,
        future_value,
    );
    TvmSeries::new(series)
}

fn series_internal_checked(
    calculated_field: TvmVariable,
    continuous_compounding: bool,
    rates: PeriodRates<'_>,
    _fractional_periods: f64,
    present_value: f64,
    future_value: f64,
    max_periods: u32,
) -> FinanceResult<TvmSeries> {
    let periods = rates.len();
    let periods_u32 = u32::try_from(periods).unwrap_or(u32::MAX);
    let total_entries = periods.checked_add(1).ok_or(FinanceError::InvalidPeriod {
        period: max_periods,
        periods: periods_u32,
        message: "series length overflows usize",
    })?;
    let mut series = Vec::new();
    series
        .try_reserve_exact(total_entries)
        .map_err(|_| FinanceError::InvalidPeriod {
            period: max_periods,
            periods: periods_u32,
            message: "failed to allocate memory for series",
        })?;
    fill_series(
        &mut series,
        calculated_field,
        continuous_compounding,
        rates,
        present_value,
        future_value,
    );
    Ok(TvmSeries::new(series))
}

fn fill_series(
    series: &mut Vec<TvmPeriod>,
    calculated_field: TvmVariable,
    continuous_compounding: bool,
    rates: PeriodRates<'_>,
    present_value: f64,
    future_value: f64,
) {
    let periods = rates.len();
    if calculated_field.is_present_value() {
        // next_value refers to the value of the period following the current one in the loop.
        let mut next_value = None;

        // Add the values at each period.
        // Start at the last period since we calculate each period's value from the following period,
        // except for the last period which simply has the future value. We'll have a period 0
        // representing the present value.
        for period in (0..=periods).rev() {
            let one_rate = if period == 0 {
                0.0
            } else {
                rates.rate_at(period - 1)
            };
            debug_assert!(one_rate.is_finite());
            debug_assert!(one_rate >= -1.0);

            // let rate_multiplier = 1.0 + one_rate;

            let (value, formula, symbolic_formula) = if period == periods {
                // This was a present value calculation so we started with a given future value. The
                // value at the end of the last period is simply the future value.
                let value = future_value;
                let formula = format!("{:.4}", value);
                let symbolic_formula = "value = fv";
                (value, formula, symbolic_formula)
            } else {
                // Since this was a present value calculation we started with the future value, that is
                // the value at the end of the last period. Here we're working with some period other
                // than the last period so we calculate this period's value based on the period after
                // it.
                let rate_next_period = rates.rate_at(period);
                if continuous_compounding {
                    let value = next_value.unwrap() / std::f64::consts::E.powf(rate_next_period);
                    let formula = format!(
                        "{:.4} = {:.4} / ({:.6} ^ {:.6})",
                        value,
                        next_value.unwrap(),
                        std::f64::consts::E,
                        rate_next_period
                    );
                    let symbolic_formula = "pv = fv / e^r";
                    (value, formula, symbolic_formula)
                } else {
                    let rate_multiplier_next_period = 1.0 + rate_next_period;
                    let value = next_value.unwrap() / rate_multiplier_next_period;
                    let formula = format!(
                        "{:.4} = {:.4} / {:.6}",
                        value,
                        next_value.unwrap(),
                        rate_multiplier_next_period
                    );
                    let symbolic_formula = "value = {next period value} / (1 + r)";
                    (value, formula, symbolic_formula)
                }
            };
            debug_assert!(value.is_finite());
            next_value = Some(value);
            series.push(TvmPeriod::new(
                period as u32,
                one_rate,
                value,
                &formula,
                symbolic_formula,
            ));
        }
        series.reverse();
    } else {
        // For a rate, periods, or future value calculation the the period-by-period values are
        // calculated the same way, starting with the present value and multiplying the value by
        // (1 + rate) for each period. The only nuance is that if we got here from a periods
        // calculation the last period may not be a full one, so there is some special handling of
        // the formulas and values.

        // For each period after 0, prev_value will hold the value of the previous period.
        let mut prev_value = None;

        // Add the values at each period.
        for period in 0..=periods {
            let one_rate = if period == 0 {
                0.0
            } else {
                rates.rate_at(period - 1)
            };
            debug_assert!(one_rate.is_finite());
            debug_assert!(one_rate >= -1.0);

            let rate_multiplier = 1.0 + one_rate;
            debug_assert!(rate_multiplier.is_finite());
            debug_assert!(rate_multiplier >= 0.0);

            let (value, formula, symbolic_formula) = if period == 0 {
                let value = -present_value;
                let formula = format!("{:.4}", value);
                let symbolic_formula = "value = pv";
                (value, formula, symbolic_formula)
            } else if calculated_field.is_periods() && period == periods {
                // We calculated periods and this may not be a whole number, so for the last
                // period use the future value. If instead we multiplied the previous
                // period's value by (1 + rate) we could overshoot the future value.
                let value = future_value;
                let formula = format!("{:.4}", value);
                let symbolic_formula = "value = fv";
                (value, formula, symbolic_formula)
            } else {
                // The usual case.
                if continuous_compounding {
                    let value = prev_value.unwrap() * std::f64::consts::E.powf(one_rate);
                    let formula = format!(
                        "{:.4} = {:.4} * ({:.6} ^ {:.6})",
                        value,
                        prev_value.unwrap(),
                        std::f64::consts::E,
                        one_rate
                    );
                    let symbolic_formula = "fv = pv * e^r";
                    (value, formula, symbolic_formula)
                } else {
                    let value = prev_value.unwrap() * rate_multiplier;
                    let formula = format!(
                        "{:.4} = {:.4} * {:.6}",
                        value,
                        prev_value.unwrap(),
                        rate_multiplier
                    );
                    let symbolic_formula = "value = {previous period value} * (1 + r)";
                    (value, formula, symbolic_formula)
                }
            };
            debug_assert!(value.is_finite());
            prev_value = Some(value);
            series.push(TvmPeriod::new(
                period as u32,
                one_rate,
                value,
                &formula,
                symbolic_formula,
            ))
        }
    }
}

fn round_fractional_periods(fractional_periods: f64) -> u32 {
    round_4(fractional_periods).ceil() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tvm_symmetry_one() {
        let rate = 0.10;
        let periods = 4;
        let present_value = -5_000.00;
        check_symmetry(rate, periods, present_value);
    }

    #[test]
    fn test_tvm_symmetry_multiple() {
        let rates = vec![
            -1.0, -0.5, -0.05, -0.005, 0.0, 0.005, 0.05, 0.5, 1.0, 10.0, 100.0,
        ];
        // let rates = vec![-0.5, -0.05, -0.005, 0.0, 0.005, 0.05, 0.5, 1.0, 10.0, 100.0];
        // let periods: Vec<u32> = vec![0, 1, 2, 5, 10, 36, 100, 1_000];
        let periods: Vec<u32> = vec![0, 1, 2, 5, 10, 36];
        let present_values: Vec<f64> = vec![-1_000_000.0, -1_234.98, -1.0, 0.0, 5.55555, 99_999.99];
        for rate_one in rates.iter() {
            for periods_one in periods.iter() {
                for present_value_one in present_values.iter() {
                    if !(*periods_one > 50 && *rate_one > 0.01) {
                        if !(*periods_one == 0 && *present_value_one != 0.0) {
                            check_symmetry(*rate_one, *periods_one, *present_value_one);
                        }
                    }
                }
            }
        }
    }

    fn check_symmetry(rate_in: f64, periods_in: u32, present_value_in: f64) {
        //bg!("check_symmetry", rate_in, periods_in, present_value_in);

        // Calculate the future value given the other three inputs so that we have all four values
        // which we can use in various combinations to confirm that all four basic TVM functions
        // return consistent values.
        let future_value_calc = future_value(rate_in, periods_in, present_value_in, false).unwrap();
        //bg!(future_value_calc);
        //bg!(future_value_calc.is_normal());

        let rate_calc = rate(periods_in, present_value_in, future_value_calc, false).unwrap();
        //bg!(rate_calc);
        if periods_in == 0 || present_value_in == 0.0 {
            // With zero periods or zero for the present value, presumably the future value is the
            // same as the present value and any periodic rate would be fine so we arbitrarily
            // return zero.
            assert_approx_equal_symmetry_test!(present_value_in, future_value_calc);
            assert_approx_equal_symmetry_test!(0.0, rate_calc);
        } else {
            //bg!(rate_calc, rate_in);
            assert_approx_equal_symmetry_test!(rate_calc, rate_in);
        }

        let fractional_periods_calc =
            periods(rate_in, present_value_in, future_value_calc, false).unwrap();
        //bg!(fractional_periods_calc);
        let periods_calc = round_4(fractional_periods_calc).ceil() as u32;
        //bg!(periods_calc);
        if rate_in == 0.0 || present_value_in == 0.0 || periods_in == 0 {
            // If the rate is zero or the present value is zero then the present value and future
            // value will be the same (but with opposite signs) and periods() will return zero since
            // no periods are required.
            assert_approx_equal_symmetry_test!(present_value_in, -future_value_calc);
            assert_eq!(0, periods_calc);
        } else if rate_in == -1.0 {
            // The investment will drop to zero by the end of the first period so periods() will
            // return 1.
            assert_approx_equal_symmetry_test!(0.0, future_value_calc);
            assert_eq!(1, periods_calc);
        } else {
            // This is the normal case and we expect periods() to return the same number of periods
            // we started with.
            assert_eq!(periods_calc, periods_in);
        }

        if future_value_calc.is_normal() {
            let present_value_calc =
                present_value(rate_in, periods_in, future_value_calc, false).unwrap();
            //bg!(present_value_calc);
            assert_approx_equal_symmetry_test!(present_value_calc, present_value_in);
        };

        // Create a list of rates that are all the same so that we can try the _schedule functions
        // For present value and future value
        let mut rates_in = vec![];
        for _ in 0..periods_in {
            rates_in.push(rate_in);
        }

        if future_value_calc.is_normal() {
            let present_value_schedule_calc =
                present_value_schedule(&rates_in, future_value_calc).unwrap();
            //bg!(present_value_schedule_calc);
            assert_approx_equal_symmetry_test!(present_value_schedule_calc, present_value_in);
        }

        let future_value_schedule_calc =
            future_value_schedule(&rates_in, present_value_in).unwrap();
        //bg!(future_value_schedule_calc);
        assert_approx_equal_symmetry_test!(future_value_schedule_calc, future_value_calc);

        // Create TvmSolution structs by solving for each of the four possible variables.
        let mut solutions = vec![
            rate_solution(periods_in, present_value_in, future_value_calc, false).unwrap(),
            periods_solution(rate_in, present_value_in, future_value_calc, false).unwrap(),
            future_value_solution(rate_in, periods_in, present_value_in, false).unwrap(),
        ];

        if future_value_calc.is_normal() {
            solutions.push(
                present_value_solution(rate_in, periods_in, future_value_calc, false).unwrap(),
            );
        }
        for solution in solutions.iter() {
            //bg!(solution);
            if solution.calculated_field().is_rate() {
                // There are a few special cases in which the calculated rate is arbitrarily set to
                // zero since any value would work. We've already checked rate_calc against those
                // special cases, so use that here for the comparison.
                if !is_approx_equal_symmetry_test!(rate_calc, solution.rate()) {
                    dbg!(rate_calc, solution.rate(), &solution);
                }
                assert_approx_equal_symmetry_test!(rate_calc, solution.rate());
            } else {
                assert_approx_equal_symmetry_test!(rate_in, solution.rate());
            }
            if solution.calculated_field().is_periods() {
                // There are a few special cases in which the number of periods might be zero or one
                // instead of matching periods_in. So check against the number returned from
                // periods().
                assert_eq!(periods_calc, solution.periods());
            } else {
                assert_eq!(periods_in, solution.periods());
            }
            assert_approx_equal_symmetry_test!(present_value_in, solution.present_value());
            assert_approx_equal_symmetry_test!(future_value_calc, solution.future_value());
        }

        let mut schedules =
            vec![future_value_schedule_solution(&rates_in, present_value_in).unwrap()];
        if future_value_calc.is_normal() {
            schedules.push(present_value_schedule_solution(&rates_in, future_value_calc).unwrap());
        }

        for schedule in schedules.iter() {
            //bg!(schedule);
            assert_eq!(periods_in, schedule.rates().len() as u32);
            assert_eq!(periods_in, schedule.periods());
            assert_approx_equal_symmetry_test!(present_value_in, schedule.present_value());
            assert_approx_equal_symmetry_test!(future_value_calc, schedule.future_value());
        }

        // Check each series in isolation.
        for solution in solutions.iter() {
            let label = format!("Solution for {:?}", solution.calculated_field());
            //bg!(&label);
            check_series_internal(
                label,
                solution.calculated_field(),
                &solution.series(),
                rate_in,
                periods_in,
                present_value_in,
                future_value_calc,
                rate_calc,
                periods_calc,
            );
        }
        for solution in schedules.iter() {
            let label = format!("Schedule for {:?}", solution.calculated_field());
            //bg!(&label);
            check_series_internal(
                label,
                solution.calculated_field(),
                &solution.series(),
                rate_in,
                periods_in,
                present_value_in,
                future_value_calc,
                rate_calc,
                periods_calc,
            );
        }

        // Confirm that all of the series have the same values for all periods regardless of how we
        // did the calculation. For the reference solution take the result of
        // future_value_solution(). It would also work to use the result of rate_solution() and
        // present_value_solution() but not periods_solution() since there are some special cases in
        // which this will create fewer periods than the other functions.
        let reference_solution = solutions
            .iter()
            .find(|solution| solution.calculated_field().is_future_value())
            .unwrap();
        let reference_series = reference_solution.series();
        for solution in solutions
            .iter()
            .filter(|solution| !solution.calculated_field().is_future_value())
        {
            let label = format!("Solution for {:?}", solution.calculated_field());
            check_series_same_values(
                reference_solution,
                &reference_series,
                label,
                solution.calculated_field(),
                &solution.series(),
            );
        }
        for schedule in schedules.iter() {
            let label = format!("Schedule for {:?}", schedule.calculated_field());
            check_series_same_values(
                reference_solution,
                &reference_series,
                label,
                schedule.calculated_field(),
                &schedule.series(),
            );
        }
    }

    fn check_series_internal(
        _label: String,
        calculated_field: &TvmVariable,
        series: &TvmSeries,
        rate_in: f64,
        periods_in: u32,
        present_value_in: f64,
        future_value_calc: f64,
        rate_calc: f64,
        periods_calc: u32,
    ) {
        //bg!(label);
        //bg!(&series);
        if calculated_field.is_periods() {
            // There are a few special cases in which the number of periods might be zero or one
            // instead of matching periods_in. So check against the number returned from
            // periods().
            assert_eq!(periods_calc + 1, series.len() as u32);
        } else {
            assert_eq!(periods_in + 1, series.len() as u32);
        }
        let mut prev_value: Option<f64> = None;
        for (period, entry) in series.iter().enumerate() {
            assert_eq!(period as u32, entry.period());
            if period == 0 {
                assert_approx_equal_symmetry_test!(0.0, entry.rate());
                // The first entry should always contain the starting value.
                assert_approx_equal_symmetry_test!(-present_value_in, entry.value());
            } else {
                // We're past period 0.
                let effective_rate = if calculated_field.is_rate() {
                    // There are a few special cases in which the calculated rate is arbitrarily set
                    // to zero since any value would work. We've already checked rate_calc against
                    // those special cases, so use that here for the comparison.
                    assert_approx_equal_symmetry_test!(rate_calc, entry.rate());
                    rate_calc
                } else {
                    assert_approx_equal_symmetry_test!(rate_in, entry.rate());
                    rate_in
                };
                // Compare this period's value to the one before.
                if is_approx_equal!(0.0, effective_rate)
                    || is_approx_equal!(0.0, prev_value.unwrap())
                {
                    // The rate is zero or the previous value was zero so each period's value should
                    // be the same as the one before.
                    assert_approx_equal_symmetry_test!(entry.value(), prev_value.unwrap());
                } else if effective_rate < 0.0 {
                    // The rate is negative so the value should be shrinking from period to period,
                    // but since the value could be negative shrinking in this case means getting
                    // closer to zero.
                    assert!(entry.value.abs() < prev_value.unwrap().abs());
                } else {
                    // The rate is negative so the value should be growing from period to period,
                    // but since the value could be negative growing in this case means moving away
                    // from zero.
                    assert!(entry.value.abs() > prev_value.unwrap().abs());
                }
                /*
                } else if present_value_in.signum() == effective_rate.signum() {
                    // Either the starting value and the rate are both positive or they're both
                    // negative. In either case each period's value should be greater than the one
                    // before.
                    assert!(entry.value() > prev_value.unwrap());
                } else {
                    // Either the starting value is positive and the rate is negative or vice versa.
                    // In either case each period's value should be smaller than the one before.
                    assert!(entry.value() < prev_value.unwrap());
                }*/
            }
            if period == series.len() - 1 {
                // This is the last period's entry. It should contain the future value.
                //bg!(future_value_calc, entry.value());
                assert_approx_equal_symmetry_test!(future_value_calc, entry.value());
            }
            prev_value = Some(entry.value());
        }
    }

    fn check_series_same_values(
        _reference_solution: &TvmSolution,
        reference_series: &TvmSeries,
        _label: String,
        calculated_field: &TvmVariable,
        series: &[TvmPeriod],
    ) {
        //bg!(reference_solution);
        //bg!(&reference_series);

        //bg!(label);
        //bg!(&series);

        if calculated_field.is_periods() && reference_series.len() != series.len() {
            // There are a few special cases in which the number of periods might be zero or one
            // instead of matching periods_in.

            // There will always be at least a period 0.
            let reference_entry = &reference_series[0];
            let entry = &series[0];
            //bg!(&reference_entry, &entry);
            assert_eq!(reference_entry.period(), entry.period());
            assert_approx_equal_symmetry_test!(reference_entry.rate(), entry.rate());
            assert_approx_equal_symmetry_test!(reference_entry.value(), entry.value());

            // Check the last period.
            let reference_entry = &reference_series.last().unwrap();
            let entry = &series.last().unwrap();
            //bg!(&reference_entry, &entry);
            if reference_series.len() > 1 && series.len() > 1 {
                assert_approx_equal_symmetry_test!(reference_entry.rate(), entry.rate());
            }
            assert_approx_equal_symmetry_test!(reference_entry.value(), entry.value());
        } else {
            // This is the usual case where we expect the two series to be identical except for
            // the formulas.

            assert_eq!(reference_series.len(), series.len());

            for (period, reference_entry) in reference_series.iter().enumerate() {
                let entry = &series[period];
                //bg!(&reference_entry, &entry);
                assert_eq!(reference_entry.period(), entry.period());
                if calculated_field.is_rate() {
                    // There are a few special cases where the calculated rate will be zero since
                    // any answer would work.
                    if entry.rate() != 0.0 {
                        assert_approx_equal_symmetry_test!(reference_entry.rate(), entry.rate());
                    }
                } else {
                    assert_approx_equal_symmetry_test!(reference_entry.rate(), entry.rate());
                }
                //bg!(reference_entry.value(), round_4(reference_entry.value()), entry.value(), round_4(entry.value()));
                assert_approx_equal_symmetry_test!(reference_entry.value(), entry.value());
                // assert_eq!(reference_entry.value.round(), entry.value.round());
            }
        }
    }

    #[test]
    fn test_continuous_symmetry_one() {
        let rate = 0.10;
        let periods = 4;
        let present_value = 5_000.00;
        check_continuous_symmetry(rate, periods, present_value);
    }

    /*
    #[test]
    fn test_symmetry_multiple() {
        let rates = vec![-1.0, -0.5, -0.05, -0.005, 0.0, 0.005, 0.05, 0.5, 1.0, 10.0, 100.0];
        // let rates = vec![-0.5, -0.05, -0.005, 0.0, 0.005, 0.05, 0.5, 1.0, 10.0, 100.0];
        // let periods: Vec<u32> = vec![0, 1, 2, 5, 10, 36, 100, 1_000];
        let periods: Vec<u32> = vec![0, 1, 2, 5, 10, 36];
        let present_values: Vec<f64> = vec![-1_000_000.0, -1_234.98, -1.0, 0.0, 5.55555, 99_999.99];
        for rate_one in rates.iter() {
            for periods_one in periods.iter() {
                for present_value_one in present_values.iter() {
                    if !(*periods_one > 50 && *rate_one > 0.01) {
                        check_symmetry(*rate_one, *periods_one, *present_value_one);
                    }
                }
            }
        }
    }
    */

    fn check_continuous_symmetry(rate_in: f64, periods_in: u32, present_value_in: f64) {
        let display = false;

        if display {
            println!();
            dbg!(
                "check_continuous_symmetry",
                rate_in,
                periods_in,
                present_value_in
            );
        }

        /*
        let fv_calc = present_value_in * std::f64::consts::E.powf(rate_in * periods_in as f64);
        dbg!(fv_calc);
        let pv_calc = fv_calc / std::f64::consts::E.powf(rate_in * periods_in as f64);
        dbg!(pv_calc);
        */

        // Calculate the future value given the other three inputs so that we have all four values
        // which we can use in various combinations to confirm that all four continuous TVM
        // functions return consistent values.
        let future_value_calc = future_value(rate_in, periods_in, present_value_in, true).unwrap();
        if display {
            dbg!(future_value_calc);
        }

        let rate_calc = rate::rate(periods_in, present_value_in, future_value_calc, true).unwrap();
        if display {
            dbg!(rate_calc);
        }
        if periods_in == 0 || present_value_in == 0.0 {
            // With zero periods or zero for the present value, presumably the future value is the
            // same as the present value and any rate would be fine so we arbitrarily
            // return zero.
            assert_approx_equal_symmetry_test!(present_value_in, future_value_calc);
            assert_approx_equal_symmetry_test!(0.0, rate_calc);
        } else {
            if display {
                dbg!(rate_calc, rate_in);
            }
            assert_approx_equal_symmetry_test!(rate_calc, rate_in);
        }

        let fractional_periods_calc =
            periods(rate_in, present_value_in, future_value_calc, true).unwrap();
        if display {
            dbg!(fractional_periods_calc);
        }
        let periods_calc = round_4(fractional_periods_calc).ceil() as u32;
        if display {
            dbg!(periods_calc);
        }
        if rate_in == 0.0 || present_value_in == 0.0 || periods_in == 0 {
            // If the rate is zero or the present value is zero then the present value and future
            // value will be the same and periods() will return zero since no periods are required.
            assert_approx_equal_symmetry_test!(present_value_in, future_value_calc);
            assert_eq!(0, periods_calc);
        } else if rate_in == -1.0 {
            // The investment will drop to zero by the end of the first period so periods() will
            // return 1.
            assert_approx_equal_symmetry_test!(0.0, future_value_calc);
            assert_eq!(1, periods_calc);
        } else {
            // This is the normal case and we expect periods() to return the same number of periods
            // we started with.
            assert_eq!(periods_calc, periods_in);
        }

        if future_value_calc.is_normal() {
            let present_value_calc =
                present_value(rate_in, periods_in, future_value_calc, true).unwrap();
            if display {
                dbg!(present_value_calc);
            }
            assert_approx_equal_symmetry_test!(present_value_calc, present_value_in);
        };

        // Create TvmSolution structs by solving for each of the four possible variables.
        let mut solutions = vec![
            rate_solution(periods_in, present_value_in, future_value_calc, true).unwrap(),
            periods_solution(rate_in, present_value_in, future_value_calc, true).unwrap(),
            future_value_solution(rate_in, periods_in, present_value_in, true).unwrap(),
        ];

        if future_value_calc.is_normal() {
            solutions.push(
                present_value_solution(rate_in, periods_in, future_value_calc, true).unwrap(),
            );
        }
        for solution in solutions.iter() {
            if display {
                dbg!(solution);
            }
            // let series = solution.series();
            // dbg!(&series);
            if solution.calculated_field().is_rate() {
                // There are a few special cases in which the calculated rate is arbitrarily set to
                // zero since any value would work. We've already checked rate_calc against those
                // special cases, so use that here for the comparison.
                assert_approx_equal_symmetry_test!(rate_calc, solution.rate());
            } else {
                assert_approx_equal_symmetry_test!(rate_in, solution.rate());
            }
            if solution.calculated_field().is_periods() {
                // There are a few special cases in which the number of periods might be zero or one
                // instead of matching periods_in. So check against the number returned from
                // periods().
                assert_eq!(periods_calc, solution.periods());
            } else {
                assert_eq!(periods_in, solution.periods());
            }
            assert_approx_equal_symmetry_test!(present_value_in, solution.present_value());
            assert_approx_equal_symmetry_test!(future_value_calc, solution.future_value());
        }

        // Check each series in isolation.
        /*
        for solution in solutions.iter() {
            let label = format!("Solution for {:?}", solution.calculated_field());
            //bg!(&label);
            check_series_internal(label, solution.calculated_field().clone(), &solution.series(), rate_in, periods_in, present_value_in, future_value_calc, rate_calc, periods_calc);
        }
        */

        // Confirm that all of the series have the same values for all periods regardless of how we
        // did the calculation. For the reference solution take the result of
        // future_value_solution(). It would also work to use the result of rate_solution() and
        // present_value_solution() but not periods_solution() since there are some special cases in
        // which this will create fewer periods than the other functions.
        let reference_solution = solutions
            .iter()
            .find(|solution| solution.calculated_field().is_future_value())
            .unwrap();
        let reference_series = reference_solution.series();
        for solution in solutions
            .iter()
            .filter(|solution| !solution.calculated_field().is_future_value())
        {
            let label = format!("Solution for {:?}", solution.calculated_field());
            check_series_same_values(
                reference_solution,
                &reference_series,
                label,
                solution.calculated_field(),
                &solution.series(),
            );
        }
    }

    #[test]
    fn test_simple_to_continuous_symmetry_one() {
        let rate = 0.10;
        let periods = 4;
        let present_value = 5_000.00;
        check_simple_to_continuous_symmetry(rate, periods, present_value);
    }

    /*
    #[test]
    fn test_symmetry_multiple() {
        let rates = vec![-1.0, -0.5, -0.05, -0.005, 0.0, 0.005, 0.05, 0.5, 1.0, 10.0, 100.0];
        // let rates = vec![-0.5, -0.05, -0.005, 0.0, 0.005, 0.05, 0.5, 1.0, 10.0, 100.0];
        // let periods: Vec<u32> = vec![0, 1, 2, 5, 10, 36, 100, 1_000];
        let periods: Vec<u32> = vec![0, 1, 2, 5, 10, 36];
        let present_values: Vec<f64> = vec![-1_000_000.0, -1_234.98, -1.0, 0.0, 5.55555, 99_999.99];
        for rate_one in rates.iter() {
            for periods_one in periods.iter() {
                for present_value_one in present_values.iter() {
                    if !(*periods_one > 50 && *rate_one > 0.01) {
                        check_symmetry(*rate_one, *periods_one, *present_value_one);
                    }
                }
            }
        }
    }
    */

    fn check_simple_to_continuous_symmetry(rate_in: f64, periods_in: u32, present_value_in: f64) {
        println!();
        dbg!(
            "check_simple_to_continuous_symmetry",
            rate_in,
            periods_in,
            present_value_in
        );

        // Calculate the future value given the other three inputs so that we have all four values
        // which we can use in various combinations to confirm that all four continuous TVM
        // functions return consistent values.
        let future_value_calc = future_value(rate_in, periods_in, present_value_in, true).unwrap();
        dbg!(future_value_calc);

        // Create TvmSolution structs with continuous compounding by solving for each of the four possible variables.
        let continuous_solutions = vec![
            rate_solution(periods_in, present_value_in, future_value_calc, true).unwrap(),
            periods_solution(rate_in, present_value_in, future_value_calc, true).unwrap(),
            present_value_solution(rate_in, periods_in, future_value_calc, true).unwrap(),
            future_value_solution(rate_in, periods_in, present_value_in, true).unwrap(),
        ];

        // For each solution with continuous compounding create a corresponding solution with
        // simple compounding.
        /*
        let simple_solutions = continuous_solutions.iter()
            .map(|continuous_solution| continuous_solution.with_simple_compounding())
            .collect::<Vec<_>>();
        */
        let simple_solutions = [
            continuous_solutions[0].rate_solution(false, None).unwrap(),
            continuous_solutions[1].periods_solution(false).unwrap(),
            continuous_solutions[2]
                .present_value_solution(false, None)
                .unwrap(),
            continuous_solutions[3]
                .future_value_solution(false, None)
                .unwrap(),
        ];

        // Compare the continuous solutions to the corresponding simple solutions.
        for (index, continuous_solution) in continuous_solutions.iter().enumerate() {
            let simple_solution = &simple_solutions[index];
            println!("\nContinuous compounding vs. simple compounding adjusting {} while keeping the other three values constant.\n", continuous_solution.calculated_field().to_string().to_lowercase());
            dbg!(&continuous_solution, &simple_solution);
            assert_eq!(
                continuous_solution.calculated_field(),
                simple_solution.calculated_field()
            );
            assert!(continuous_solution.continuous_compounding());
            assert!(!simple_solution.continuous_compounding());
            if continuous_solution.calculated_field().is_rate() {
                // We expect the rate to be lower with continuous compounding when the other three
                // inputs are held constant.
                assert!(continuous_solution.rate().abs() < simple_solution.rate().abs());
            } else {
                // The rate was an input rather than being calculated, so it should be the same.
                assert_eq!(continuous_solution.rate(), simple_solution.rate());
            }
            if continuous_solution.calculated_field().is_periods() {
                // We expect the fractional periods to be the same or lower with continuous
                // compounding when the other three inputs are held constant.
                assert!(
                    continuous_solution.fractional_periods()
                        <= simple_solution.fractional_periods()
                );
                // Depending on rounding the number of periods may be the same or less for
                // continuous compounding.
                assert!(continuous_solution.periods() <= simple_solution.periods());
            } else {
                // The number of periods was an input rather than being calculated, so it should be
                // the same.
                assert_eq!(continuous_solution.periods(), simple_solution.periods());
            }
            if continuous_solution.calculated_field().is_present_value() {
                // We expect the present value to be lower with continuous compounding when the
                // other three inputs are held constant. This is because it takes less of an initial
                // investment to reach the same final value.
                assert!(
                    continuous_solution.present_value().abs()
                        < simple_solution.present_value().abs()
                );
            } else {
                // The present value was an input rather than being calculated, so it should be the
                // same.
                assert_eq!(
                    continuous_solution.present_value(),
                    simple_solution.present_value()
                );
            }
            if continuous_solution.calculated_field().is_future_value() {
                // We expect the future value to be higher with continuous compounding when the
                // other three inputs are held constant.
                assert!(
                    continuous_solution.future_value().abs() > simple_solution.future_value().abs()
                );
            } else {
                // The future value was an input rather than being calculated, so it should be the
                // same.
                assert_eq!(
                    continuous_solution.future_value(),
                    simple_solution.future_value()
                );
            }
            assert_ne!(continuous_solution.formula(), simple_solution.formula());
            assert_ne!(
                continuous_solution.symbolic_formula(),
                simple_solution.symbolic_formula()
            );
        }

        // For each solution with simple compounding create a corresponding solution with
        // continuous compounding. This should get us back to the equivalents of our original list
        // of solutions with continuous compounding.
        /*
        let continuous_solutions_round_trip = simple_solutions.iter()
            .map(|simple_solution| simple_solution.with_continuous_compounding())
            .collect::<Vec<_>>();
        */
        let continuous_solutions_round_trip = [
            continuous_solutions[0].rate_solution(true, None).unwrap(),
            continuous_solutions[1].periods_solution(true).unwrap(),
            continuous_solutions[2]
                .present_value_solution(true, None)
                .unwrap(),
            continuous_solutions[3]
                .future_value_solution(true, None)
                .unwrap(),
        ];

        // Compare the recently created continuous solutions to the original continuous solutions.
        for (index, solution) in continuous_solutions.iter().enumerate() {
            let solution_round_trip = &continuous_solutions_round_trip[index];
            println!("\nOriginal continuous compounding vs. derived continuous compounding where the calculated field is {}.\n", solution.calculated_field().to_string().to_lowercase());
            dbg!(&solution, &solution_round_trip);
            assert_eq!(solution, solution_round_trip);
        }
        /*
        for (calculated_field, continuous_solution) in continuous_solutions.iter() {
            dbg!(&continuous_solution);
            dbg!(&continuous_solution.series());

        }
        */

        // Check each series in isolation.
        /*
        for solution in solutions.iter() {
            let label = format!("Solution for {:?}", solution.calculated_field());
            //bg!(&label);
            check_series_internal(label, solution.calculated_field().clone(), &solution.series(), rate_in, periods_in, present_value_in, future_value_calc, rate_calc, periods_calc);
        }
        */

        /*
        // Confirm that all of the series have the same values for all periods regardless of how we
        // did the calculation. For the reference solution take the result of
        // future_value_solution(). It would also work to use the result of rate_solution() and
        // present_value_solution() but not periods_solution() since there are some special cases in
        // which this will create fewer periods than the other functions.
        let reference_solution = solutions.iter().find(|x| x.calculated_field().is_future_value()).unwrap();
        for solution in solutions.iter().filter(|x| !x.calculated_field().is_future_value()) {
            let label = format!("Solution for {:?}", solution.calculated_field());
            check_series_same_values(reference_solution, label, solution.calculated_field().clone(), &solution.series());
        }
        */
    }

    fn setup_for_compounding_periods() -> (TvmSolution, Vec<u32>) {
        let rate = 0.10;
        let periods = 4;
        let present_value = 5_000.00;
        let compounding_periods = vec![1, 2, 4, 6, 12, 24, 52, 365];
        (
            future_value_solution(rate, periods, present_value, false).unwrap(),
            compounding_periods,
        )
    }

    #[test]
    fn test_with_compounding_periods_vary_future_value() {
        println!("\ntest_with_compounding_periods_vary_future_value()\n");

        let (solution, compounding_periods) = setup_for_compounding_periods();
        dbg!(&compounding_periods);

        for one_compounding_period in compounding_periods.iter() {
            println!("\nSimple compounding original vs. compounding periods = {} while varying future value.\n", one_compounding_period);
            dbg!(
                &solution,
                solution
                    .future_value_solution(false, Some(*one_compounding_period))
                    .unwrap()
            );
        }
    }

    #[test]
    fn test_with_compounding_periods_vary_present_value() {
        println!("\ntest_with_compounding_periods_vary_present_value()\n");

        let (solution, compounding_periods) = setup_for_compounding_periods();
        dbg!(&compounding_periods);

        for one_compounding_period in compounding_periods.iter() {
            println!("\nSimple compounding original vs. compounding periods = {} while varying present value.\n", one_compounding_period);
            dbg!(
                &solution,
                solution
                    .present_value_solution(false, Some(*one_compounding_period))
                    .unwrap()
            );
        }
    }

    #[test]
    fn series_checked_rejects_u32_max_periods_without_allocating() {
        let solution = future_value_solution(0.0, u32::MAX, -1_000.0, false).unwrap();
        let err = solution.series_checked(10_000).unwrap_err();
        assert!(matches!(
            err,
            FinanceError::InvalidPeriod {
                period: 10_000,
                periods: u32::MAX,
                ..
            }
        ));
    }

    #[test]
    fn series_checked_rejects_oom_even_when_cap_is_u32_max() {
        let solution = future_value_solution(0.0, u32::MAX, -1_000.0, false).unwrap();
        let err = solution.series_checked(u32::MAX).unwrap_err();
        assert!(matches!(
            err,
            FinanceError::InvalidPeriod {
                period: u32::MAX,
                periods: u32::MAX,
                ..
            }
        ));
    }

    fn assert_series_eq(left: &TvmSeries, right: &TvmSeries) {
        assert_eq!(left.len(), right.len());
        for (a, b) in left.iter().zip(right.iter()) {
            assert_eq!(a.period(), b.period());
            assert_eq!(a.rate(), b.rate());
            assert_eq!(a.value(), b.value());
            assert_eq!(a.formula(), b.formula());
            assert_eq!(a.symbolic_formula(), b.symbolic_formula());
        }
    }

    #[test]
    fn series_checked_matches_series_for_fv_and_pv() {
        let fv = future_value_solution(0.05, 6, -1_000.0, false).unwrap();
        assert_series_eq(&fv.series_checked(6).unwrap(), &fv.series());
        assert!(matches!(
            fv.series_checked(5),
            Err(FinanceError::InvalidPeriod {
                period: 5,
                periods: 6,
                ..
            })
        ));

        let pv = present_value_solution(0.04, 5, 1_500.0, false).unwrap();
        assert_series_eq(&pv.series_checked(5).unwrap(), &pv.series());

        let pv_cont = present_value_solution(0.04, 5, 1_500.0, true).unwrap();
        assert_series_eq(&pv_cont.series_checked(5).unwrap(), &pv_cont.series());
    }

    #[test]
    fn schedule_series_checked_enforces_bound_and_matches_series() {
        let sched = future_value_schedule_solution(&[0.03, 0.04, 0.05], -1_000.0).unwrap();
        assert_series_eq(&sched.series_checked(3).unwrap(), &sched.series());
        assert!(matches!(
            sched.series_checked(2),
            Err(FinanceError::InvalidPeriod {
                period: 2,
                periods: 3,
                ..
            })
        ));
    }
}
