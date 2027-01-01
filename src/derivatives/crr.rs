//! # Cox–Ross–Rubinstein (CRR) binomial tree
//!
//! Discrete multiperiod tree for **European and American** equity-style options
//! under continuous rates and continuous dividend yield (same \((S,K,T,r,q,\sigma)\)
//! language as BSM).
//!
//! ---
//!
//! ## Trading perspective
//!
//! | Question | Tree answer |
//! |----------|-------------|
//! | Fair value with **early exercise**? | American put (and call when \(q>0\)) |
//! | How far from European BSM? | Early-exercise premium = American − European tree |
//! | What IV is the **mid** implying (American)? | [`american_implied_vol`] |
//! | Teaching / audit? | [`crr_solution`] + node table for small \(N\) |
//!
//! European CRR → BSM as \(N\to\infty\) (within model assumptions).
//!
//! ---
//!
//! ## Engineering perspective
//!
//! - Hot path: [`crr_price`] with fixed [`CrrParams`] (steps often 100–500).  
//! - Greeks: tree Δ/Γ from first-step nodes; vega via bump (finite difference).  
//! - Teaching: [`crr_solution::print_table`] prints **layer 0…min(N, max_print)** node values.  
//! - Cost: \(O(N^2)\) nodes — not nanosecond; use closed form for European when valid.  
//! - Risk-neutral \(p^*\) must lie in \([0,1]\); otherwise [`crr_price`] returns
//!   [`FinanceError::Unsolvable`] (do not silently clamp).
//!
//! ## CRR mechanics
//!
//! ```text
//! Δt = T/N
//! u  = exp(σ √Δt),  d = 1/u
//! p* = (e^{(r−q)Δt} − d) / (u − d)     risk-neutral up probability
//! disc = e^{−r Δt}
//!
//! Terminal: max(S u^j d^{N−j} − K, 0)  (call) / put dual
//! Backward: cont = disc [ p* V_up + (1−p*) V_down ]
//! American: V = max(exercise, cont)
//! ```
//!
//! ## Word problem
//!
//! > S=K=100, T=1, r=5%, q=0, σ=20%, N=100. American put vs European put?
//!
//! American ≥ European; early-exercise premium often small but positive for puts.
//!
//! ```
//! use finance_solution::derivatives::{
//!     crr_price, CrrParams, ExerciseStyle, OptionType,
//! };
//! let p = CrrParams::new(100.0, 100.0, 1.0, 0.05, 0.0, 0.20, 100, ExerciseStyle::American);
//! let am = crr_price(p, OptionType::Put).unwrap();
//! let eu = crr_price(p.with_style(ExerciseStyle::European), OptionType::Put).unwrap();
//! assert!(am + 1e-12 >= eu);
//! ```

use crate::derivatives::types::OptionType;
use crate::util::error::{require_finite, FinanceError, FinanceResult};
use crate::{columns_with_strings, print_table_locale_opt};

/// European vs American exercise at each node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExerciseStyle {
    European,
    American,
}

impl ExerciseStyle {
    pub fn is_american(self) -> bool {
        matches!(self, ExerciseStyle::American)
    }
}

/// CRR tree inputs (equity-style continuous \(q\)).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrrParams {
    pub spot: f64,
    pub strike: f64,
    pub time_years: f64,
    pub rate: f64,
    pub dividend_yield: f64,
    pub vol: f64,
    /// Number of time steps \(N \ge 1\).
    pub steps: usize,
    pub style: ExerciseStyle,
}

impl CrrParams {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        spot: f64,
        strike: f64,
        time_years: f64,
        rate: f64,
        dividend_yield: f64,
        vol: f64,
        steps: usize,
        style: ExerciseStyle,
    ) -> Self {
        Self {
            spot,
            strike,
            time_years,
            rate,
            dividend_yield,
            vol,
            steps,
            style,
        }
    }

    pub fn with_style(mut self, style: ExerciseStyle) -> Self {
        self.style = style;
        self
    }

    /// ATM one-year fixture.
    pub const fn atm_one_year(
        spot: f64,
        rate: f64,
        vol: f64,
        steps: usize,
        style: ExerciseStyle,
    ) -> Self {
        Self::new(spot, spot, 1.0, rate, 0.0, vol, steps, style)
    }
}

/// Tree first-order risk (Δ/Γ from nodes; vega bumped).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrrGreeks {
    pub delta: f64,
    pub gamma: f64,
    /// Finite-difference ∂V/∂σ per +1.0 absolute vol.
    pub vega: f64,
}

impl CrrGreeks {
    #[inline]
    pub fn vega_per_vol_point(self) -> f64 {
        self.vega / 100.0
    }
}

/// One node for teaching tables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrrNode {
    pub step: usize,
    pub up_moves: usize,
    pub stock: f64,
    pub option: f64,
    pub exercise: f64,
    pub continuation: f64,
    /// True if American and exercise > continuation (within eps).
    pub early_exercise: bool,
}

/// Full teaching solution.
#[derive(Clone, Debug)]
pub struct CrrSolution {
    pub option_type: OptionType,
    pub params: CrrParams,
    pub price: f64,
    pub greeks: CrrGreeks,
    /// All nodes when `steps <= print_cap` at build; else empty (use price only).
    pub nodes: Vec<CrrNode>,
    formula: String,
    symbolic_formula: String,
}

impl CrrSolution {
    pub fn formula(&self) -> &str {
        &self.formula
    }
    pub fn symbolic_formula(&self) -> &str {
        &self.symbolic_formula
    }

    /// Print node table (empty if tree was large and nodes not retained).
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
        if self.nodes.is_empty() {
            println!(
                "(no node table: steps={} > capture cap; price={:.6})",
                self.params.steps, self.price
            );
            return;
        }
        let columns = columns_with_strings(&[
            ("step", "i", true),
            ("ups", "i", true),
            ("stock", "f", true),
            ("option", "f", true),
            ("exercise", "f", true),
            ("cont", "f", true),
            ("early", "s", true),
        ]);
        let data = self
            .nodes
            .iter()
            .map(|n| {
                vec![
                    n.step.to_string(),
                    n.up_moves.to_string(),
                    n.stock.to_string(),
                    n.option.to_string(),
                    n.exercise.to_string(),
                    n.continuation.to_string(),
                    if n.early_exercise { "Y" } else { "" }.to_string(),
                ]
            })
            .collect();
        print_table_locale_opt(&columns, data, locale, precision);
    }
}

/// Validated CRR pack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidatedCrr {
    params: CrrParams,
}

impl ValidatedCrr {
    pub fn new(params: CrrParams) -> FinanceResult<Self> {
        validate_crr_params(params)?;
        ensure_risk_neutral_prob(params)?;
        Ok(Self { params })
    }

    pub fn params(self) -> CrrParams {
        self.params
    }

    /// Prices the option. See [`crr_price`] for errors, including non-finite computed prices.
    ///
    /// # Examples
    /// ```
    /// use finance_solution::derivatives::{CrrParams, ExerciseStyle, OptionType, ValidatedCrr};
    /// let p = CrrParams::atm_one_year(100.0, 0.05, 0.20, 10, ExerciseStyle::European);
    /// assert!(ValidatedCrr::new(p).unwrap().price(OptionType::Call).unwrap() > 0.0);
    /// ```
    pub fn price(self, option_type: OptionType) -> FinanceResult<f64> {
        let price = price_unchecked(self.params, option_type).0;
        require_finite("crr_price", price)?;
        Ok(price)
    }

    /// Computes the tree Greeks. See [`crr_greeks`] for errors, including non-finite computed Greeks.
    ///
    /// # Examples
    /// ```
    /// use finance_solution::derivatives::{CrrParams, ExerciseStyle, OptionType, ValidatedCrr};
    /// let p = CrrParams::atm_one_year(100.0, 0.05, 0.20, 10, ExerciseStyle::European);
    /// assert!(ValidatedCrr::new(p).unwrap().greeks(OptionType::Call).unwrap().delta > 0.0);
    /// ```
    pub fn greeks(self, option_type: OptionType) -> FinanceResult<CrrGreeks> {
        crr_greeks(self.params, option_type)
    }
}

/// CRR binomial price for a European or American call or put.
///
/// At expiry (`T = 0`) the price is the intrinsic value. With zero volatility and positive time,
/// the price is the discounted intrinsic value of the forward.
///
/// # Errors
/// Returns an error if any input is non-finite, spot or strike is not positive, time or volatility
/// is negative, or `steps` is zero. Returns [`crate::FinanceError::Unsolvable`] if the risk-neutral
/// probability is outside [0, 1] or the up/down factors are degenerate.
///
/// Returns [`crate::FinanceError::NonFinite`] with field `"crr_price"` if the computed price is
/// NaN or infinite, for example when an extremely negative rate makes the discounted value overflow.
///
/// # Examples
/// ```
/// use finance_solution::derivatives::{crr_price, CrrParams, ExerciseStyle, OptionType};
/// use finance_solution::FinanceError;
///
/// let p = CrrParams::atm_one_year(100.0, 0.05, 0.20, 100, ExerciseStyle::European);
/// assert!((crr_price(p, OptionType::Call).unwrap() - 10.45).abs() < 0.1);
///
/// // Equal rates keep the risk-neutral probability valid, but discounting still overflows.
/// let extreme = CrrParams { rate: -1000.0, dividend_yield: -1000.0, ..p };
/// assert_eq!(
///     crr_price(extreme, OptionType::Put),
///     Err(FinanceError::NonFinite { field: "crr_price", value: f64::INFINITY })
/// );
///
/// // At expiry the rate no longer affects the payoff.
/// let expired = CrrParams { time_years: 0.0, spot: 90.0, ..extreme };
/// assert_eq!(crr_price(expired, OptionType::Put).unwrap(), 10.0);
/// ```
pub fn crr_price(params: CrrParams, option_type: OptionType) -> FinanceResult<f64> {
    validate_crr_params(params)?;
    ensure_risk_neutral_prob(params)?;
    let price = price_unchecked(params, option_type).0;
    require_finite("crr_price", price)?;
    Ok(price)
}

/// Tree Δ/Γ + FD vega.
///
/// Delta and gamma come from the tree nodes; vega is a finite difference per +1.0 absolute
/// volatility (see [`CrrGreeks`]).
///
/// # Errors
/// Returns an error if any input is non-finite, spot or strike is not positive, time or volatility
/// is negative, or `steps` is zero. Returns [`crate::FinanceError::Unsolvable`] if the risk-neutral
/// probability is outside [0, 1] or the up/down factors are degenerate.
///
/// Returns [`crate::FinanceError::NonFinite`] for the first non-finite Greek, in the order delta,
/// gamma, vega. The error's field identifies the Greek, for example `"crr_greeks.vega"`. The price
/// itself can still be finite in such cases; use [`crr_price`] to check the price independently.
///
/// # Examples
/// ```
/// use finance_solution::derivatives::{crr_greeks, crr_price, CrrParams, ExerciseStyle, OptionType};
/// use finance_solution::FinanceError;
///
/// let p = CrrParams::atm_one_year(100.0, 0.05, 0.20, 100, ExerciseStyle::European);
/// assert!(crr_greeks(p, OptionType::Call).unwrap().delta > 0.0);
///
/// // The base price is finite, but the upper volatility bump overflows the upward tree move.
/// let extreme = CrrParams::atm_one_year(1e-300, 0.0, 705.0, 1, ExerciseStyle::European);
/// assert!(crr_price(extreme, OptionType::Call).unwrap().is_finite());
/// assert!(matches!(
///     crr_greeks(extreme, OptionType::Call),
///     Err(FinanceError::NonFinite { field: "crr_greeks.vega", .. })
/// ));
/// ```
pub fn crr_greeks(params: CrrParams, option_type: OptionType) -> FinanceResult<CrrGreeks> {
    validate_crr_params(params)?;
    ensure_risk_neutral_prob(params)?;
    let greeks = greeks_unchecked(params, option_type);
    check_greeks(&greeks)?;
    Ok(greeks)
}

/// Teaching solution; retains nodes when `steps <= 12` (readable table).
///
/// At extreme volatility, a captured node can have an infinite underlying value representing a
/// limiting case even though the option's price and Greeks are finite. This function checks the
/// resulting price and Greeks, and retains such limiting nodes.
///
/// # Errors
/// Returns an error if any input is non-finite, spot or strike is not positive, time or volatility
/// is negative, or `steps` is zero. Returns [`crate::FinanceError::Unsolvable`] if the risk-neutral
/// probability is outside [0, 1] or the up/down factors are degenerate.
///
/// Returns [`crate::FinanceError::NonFinite`] if the computed price is NaN or infinite (field
/// `"crr_price"`), or otherwise if any Greek is NaN or infinite (see [`crr_greeks`]).
///
/// # Examples
/// ```
/// use finance_solution::derivatives::{crr_solution, CrrParams, ExerciseStyle, OptionType};
/// use finance_solution::FinanceError;
///
/// let p = CrrParams::atm_one_year(100.0, 0.05, 0.20, 3, ExerciseStyle::American);
/// let sol = crr_solution(p, OptionType::Put).unwrap();
/// assert!(sol.price > 0.0);
/// assert!(!sol.nodes.is_empty());
///
/// let extreme = CrrParams { rate: -1000.0, dividend_yield: -1000.0, ..p };
/// assert!(matches!(
///     crr_solution(extreme, OptionType::Put),
///     Err(FinanceError::NonFinite { field: "crr_price", value }) if value == f64::INFINITY
/// ));
/// ```
pub fn crr_solution(params: CrrParams, option_type: OptionType) -> FinanceResult<CrrSolution> {
    validate_crr_params(params)?;
    ensure_risk_neutral_prob(params)?;
    let capture = params.steps <= 12;
    let (price, nodes) = if capture {
        let (px, nd) = price_with_nodes(params, option_type, true);
        (px, nd)
    } else {
        (price_unchecked(params, option_type).0, Vec::new())
    };
    require_finite("crr_price", price)?;
    let greeks = greeks_unchecked(params, option_type);
    check_greeks(&greeks)?;
    let style = match params.style {
        ExerciseStyle::European => "European",
        ExerciseStyle::American => "American",
    };
    let formula = format!(
        "{option_type} CRR {style} S={} K={} T={} r={} q={} σ={} N={} → {:.6}",
        params.spot,
        params.strike,
        params.time_years,
        params.rate,
        params.dividend_yield,
        params.vol,
        params.steps,
        price
    );
    let symbolic =
        "u=e^{σ√Δt}, d=1/u, p*=(e^{(r-q)Δt}-d)/(u-d); V=max(exercise, disc·E*[V]) American"
            .to_string();
    Ok(CrrSolution {
        option_type,
        params,
        price,
        greeks,
        nodes,
        formula,
        symbolic_formula: symbolic,
    })
}

/// American (or European) implied vol via Newton on CRR price + FD vega.
///
/// Uses the same Newton + bisection pattern as European closed-form IV.
pub fn tree_implied_vol(
    params: CrrParams,
    option_type: OptionType,
    market_price: f64,
) -> FinanceResult<f64> {
    validate_crr_params(params)?;
    // Seed `params.vol` is unused by the solver; do not reject a legal IV because a
    // dummy σ made p* illegal. Probes that leave [0, 1] return NaN (no clamp).
    require_finite("market_price", market_price)?;
    if market_price < 0.0 {
        return Err(FinanceError::Unsolvable {
            message: "market_price must be non-negative",
        });
    }
    if params.time_years == 0.0 {
        return Err(FinanceError::Unsolvable {
            message: "implied vol undefined at expiry (T=0)",
        });
    }
    // Intrinsic floor for American (and European at T>0 can be above discounted intrinsic)
    let intrinsic = match option_type {
        OptionType::Call => (params.spot - params.strike).max(0.0),
        OptionType::Put => (params.strike - params.spot).max(0.0),
    };
    if market_price + 1e-12 < intrinsic && params.style.is_american() {
        return Err(FinanceError::Unsolvable {
            message: "market_price below American intrinsic floor",
        });
    }

    crate::derivatives::implied_vol::solve_implied_vol(
        market_price,
        |sigma| {
            let mut p = params;
            p.vol = sigma;
            price_unchecked(p, option_type).0
        },
        |sigma| {
            let mut p = params;
            p.vol = sigma;
            greeks_unchecked(p, option_type).vega
        },
    )
}

/// Alias: American IV when style is American (any style works).
pub fn american_implied_vol(
    params: CrrParams,
    option_type: OptionType,
    market_price: f64,
) -> FinanceResult<f64> {
    tree_implied_vol(params, option_type, market_price)
}

/// Live CRR contract — same role as [`crate::derivatives::BsmState`] for the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct CrrState {
    params: CrrParams,
    option_type: OptionType,
}

impl CrrState {
    pub fn new(params: CrrParams, option_type: OptionType) -> FinanceResult<Self> {
        validate_crr_params(params)?;
        ensure_risk_neutral_prob(params)?;
        Ok(Self {
            params,
            option_type,
        })
    }

    pub fn params(&self) -> CrrParams {
        self.params
    }

    pub fn option_type(&self) -> OptionType {
        self.option_type
    }

    pub fn set_spot(&mut self, spot: f64) -> FinanceResult<()> {
        let mut p = self.params;
        p.spot = spot;
        validate_crr_params(p)?;
        ensure_risk_neutral_prob(p)?;
        self.params = p;
        Ok(())
    }

    pub fn set_vol(&mut self, vol: f64) -> FinanceResult<()> {
        let mut p = self.params;
        p.vol = vol;
        validate_crr_params(p)?;
        ensure_risk_neutral_prob(p)?;
        self.params = p;
        Ok(())
    }

    pub fn price(&self) -> FinanceResult<f64> {
        let price = price_unchecked(self.params, self.option_type).0;
        require_finite("crr_price", price)?;
        Ok(price)
    }

    pub fn greeks(&self) -> FinanceResult<CrrGreeks> {
        let greeks = greeks_unchecked(self.params, self.option_type);
        check_greeks(&greeks)?;
        Ok(greeks)
    }
}

fn validate_crr_params(p: CrrParams) -> FinanceResult<()> {
    require_finite("spot", p.spot)?;
    require_finite("strike", p.strike)?;
    require_finite("time_years", p.time_years)?;
    require_finite("rate", p.rate)?;
    require_finite("dividend_yield", p.dividend_yield)?;
    require_finite("vol", p.vol)?;
    if p.spot <= 0.0 || p.strike <= 0.0 {
        return Err(FinanceError::InvalidCashflow {
            message: "spot and strike must be strictly positive",
        });
    }
    if p.time_years < 0.0 {
        return Err(FinanceError::Unsolvable {
            message: "time_years must be non-negative",
        });
    }
    if p.vol < 0.0 {
        return Err(FinanceError::Unsolvable {
            message: "vol must be non-negative",
        });
    }
    if p.steps == 0 {
        return Err(FinanceError::Unsolvable {
            message: "CRR steps must be >= 1",
        });
    }
    Ok(())
}

/// Risk-neutral up probability must lie in \[0, 1\] for the CRR step size.
fn ensure_risk_neutral_prob(p: CrrParams) -> FinanceResult<()> {
    if p.time_years == 0.0 || p.vol == 0.0 {
        return Ok(());
    }
    let dt = p.time_years / p.steps as f64;
    let u = (p.vol * dt.sqrt()).exp();
    let d = 1.0 / u;
    let a = ((p.rate - p.dividend_yield) * dt).exp();
    let denom = u - d;
    if denom <= 0.0 {
        return Err(FinanceError::Unsolvable {
            message: "CRR up/down factors degenerate (check vol and steps)",
        });
    }
    let p_star = (a - d) / denom;
    if !(0.0..=1.0).contains(&p_star) {
        return Err(FinanceError::Unsolvable {
            message: "CRR risk-neutral probability outside [0, 1]; reduce steps or check r,q,σ,T",
        });
    }
    Ok(())
}

/// Tree layers used for price and finite-difference-free Δ/Γ.
struct TreeResult {
    price: f64,
    /// Option values at step 1: (0 ups / down node, 1 up).
    step1: Option<(f64, f64)>,
    /// Option values at step 2: (0, 1, 2 ups).
    step2: Option<(f64, f64, f64)>,
    /// CRR up factor for this tree (needed for stock spacing in Δ/Γ).
    u: f64,
    d: f64,
    nodes: Vec<CrrNode>,
}

/// Returns (price, dummy triple for call sites that only need price.0).
fn price_unchecked(p: CrrParams, option_type: OptionType) -> (f64, (f64, f64, f64)) {
    let tr = tree_core_full(p, option_type, false);
    let trip = match tr.step1 {
        Some((dn, up)) => (up, tr.price, dn),
        None => (tr.price, tr.price, tr.price),
    };
    (tr.price, trip)
}

fn price_with_nodes(p: CrrParams, option_type: OptionType, capture: bool) -> (f64, Vec<CrrNode>) {
    let tr = tree_core_full(p, option_type, capture);
    (tr.price, tr.nodes)
}

#[inline]
fn check_greeks(g: &CrrGreeks) -> FinanceResult<()> {
    let finite = g.delta.is_finite() & g.gamma.is_finite() & g.vega.is_finite();
    if finite {
        return Ok(());
    }
    require_finite("crr_greeks.delta", g.delta)?;
    require_finite("crr_greeks.gamma", g.gamma)?;
    require_finite("crr_greeks.vega", g.vega)
}

fn greeks_unchecked(p: CrrParams, option_type: OptionType) -> CrrGreeks {
    if p.time_years == 0.0 || p.steps == 0 {
        let delta = match option_type {
            OptionType::Call => {
                if p.spot > p.strike {
                    1.0
                } else if p.spot < p.strike {
                    0.0
                } else {
                    0.5
                }
            }
            OptionType::Put => {
                if p.spot < p.strike {
                    -1.0
                } else if p.spot > p.strike {
                    0.0
                } else {
                    -0.5
                }
            }
        };
        return CrrGreeks {
            delta,
            gamma: 0.0,
            vega: 0.0,
        };
    }

    let tr = tree_core_full(p, option_type, false);
    let (delta, gamma) = match tr.step1 {
        Some((v_dn, v_up)) if (tr.u - tr.d).abs() > 1e-14 => {
            let s_up = p.spot * tr.u;
            let s_dn = p.spot * tr.d;
            let delta = (v_up - v_dn) / (s_up - s_dn);
            let gamma = match tr.step2 {
                Some((v_dd, v_ud, v_uu)) if p.steps >= 2 => {
                    let s_uu = p.spot * tr.u * tr.u;
                    let s_ud = p.spot * tr.u * tr.d;
                    let s_dd = p.spot * tr.d * tr.d;
                    if (s_uu - s_ud).abs() > 1e-14 && (s_ud - s_dd).abs() > 1e-14 {
                        let d_u = (v_uu - v_ud) / (s_uu - s_ud);
                        let d_d = (v_ud - v_dd) / (s_ud - s_dd);
                        (d_u - d_d) / (0.5 * (s_uu - s_dd))
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };
            (delta, gamma)
        }
        _ => (0.0, 0.0),
    };

    let h = (p.vol * 0.01).max(1e-4);
    let mut p_up = p;
    p_up.vol = p.vol + h;
    let mut p_dn = p;
    p_dn.vol = (p.vol - h).max(1e-8);
    let v_sigma_up = price_unchecked(p_up, option_type).0;
    let v_sigma_dn = price_unchecked(p_dn, option_type).0;
    let vega = (v_sigma_up - v_sigma_dn) / (p_up.vol - p_dn.vol);

    CrrGreeks { delta, gamma, vega }
}

fn payoff(s: f64, k: f64, option_type: OptionType) -> f64 {
    match option_type {
        OptionType::Call => (s - k).max(0.0),
        OptionType::Put => (k - s).max(0.0),
    }
}

/// Build CRR tree. Captures step-1 / step-2 option values from the **same** tree
/// (critical for N=1 Δ and for Γ). Does **not** reprice independent sub-trees.
fn tree_core_full(p: CrrParams, option_type: OptionType, capture: bool) -> TreeResult {
    let n = p.steps;
    if p.time_years == 0.0 {
        let px = payoff(p.spot, p.strike, option_type);
        return TreeResult {
            price: px,
            step1: None,
            step2: None,
            u: 1.0,
            d: 1.0,
            nodes: Vec::new(),
        };
    }
    if p.vol == 0.0 {
        let f = p.spot * ((p.rate - p.dividend_yield) * p.time_years).exp();
        let disc = (-p.rate * p.time_years).exp();
        let european = disc * payoff(f, p.strike, option_type);
        // American can exercise immediately; do not skip that premium.
        let px = if p.style.is_american() {
            european.max(payoff(p.spot, p.strike, option_type))
        } else {
            european
        };
        return TreeResult {
            price: px,
            step1: None,
            step2: None,
            u: 1.0,
            d: 1.0,
            nodes: Vec::new(),
        };
    }

    let dt = p.time_years / n as f64;
    let x = p.vol * dt.sqrt(); // σ√Δt; u = e^x, S·u^j·d^{k-j} = S·exp((2j-k)x)
    let u = x.exp();
    let d = 1.0 / u;
    let a = ((p.rate - p.dividend_yield) * dt).exp();
    let denom = u - d;
    if denom <= 0.0 {
        return TreeResult {
            price: f64::NAN,
            step1: None,
            step2: None,
            u,
            d,
            nodes: Vec::new(),
        };
    }
    let p_star = (a - d) / denom;
    if !(0.0..=1.0).contains(&p_star) {
        // No silent clamp: IV / FD vega must see a failed probe, not a biased tree.
        return TreeResult {
            price: f64::NAN,
            step1: None,
            step2: None,
            u,
            d,
            nodes: Vec::new(),
        };
    }
    let disc = (-p.rate * dt).exp();
    let q_star = 1.0 - p_star;

    // Ping-pong two buffers of length N+1 (no per-layer allocation).
    let mut buf_a = vec![0.0; n + 1];
    let mut buf_b = vec![0.0; n + 1];
    for j in 0..=n {
        let s = p.spot * ((2.0 * j as f64 - n as f64) * x).exp();
        buf_a[j] = payoff(s, p.strike, option_type);
    }

    let mut nodes = Vec::new();
    if capture {
        for j in 0..=n {
            let s = p.spot * ((2.0 * j as f64 - n as f64) * x).exp();
            let ex = payoff(s, p.strike, option_type);
            nodes.push(CrrNode {
                step: n,
                up_moves: j,
                stock: s,
                option: buf_a[j],
                exercise: ex,
                continuation: buf_a[j],
                early_exercise: false,
            });
        }
    }

    let mut step1 = if n == 1 {
        Some((buf_a[0], buf_a[1]))
    } else {
        None
    };
    let mut step2 = if n == 2 {
        Some((buf_a[0], buf_a[1], buf_a[2]))
    } else {
        None
    };

    let mut use_a = true;
    for step in (0..n).rev() {
        let (cur, nxt) = if use_a {
            (&buf_a, &mut buf_b)
        } else {
            (&buf_b, &mut buf_a)
        };
        for j in 0..=step {
            let s = p.spot * ((2.0 * j as f64 - step as f64) * x).exp();
            let cont = disc * (p_star * cur[j + 1] + q_star * cur[j]);
            let ex = payoff(s, p.strike, option_type);
            let val = match p.style {
                ExerciseStyle::European => cont,
                ExerciseStyle::American => cont.max(ex),
            };
            nxt[j] = val;
            if capture {
                nodes.push(CrrNode {
                    step,
                    up_moves: j,
                    stock: s,
                    option: val,
                    exercise: ex,
                    continuation: cont,
                    early_exercise: p.style.is_american() && ex > cont + 1e-12,
                });
            }
        }
        use_a = !use_a;
        let cur_now: &[f64] = if use_a { &buf_a } else { &buf_b };
        if step == 1 {
            step1 = Some((cur_now[0], cur_now[1]));
        }
        if step == 2 {
            step2 = Some((cur_now[0], cur_now[1], cur_now[2]));
        }
    }

    let price = if use_a { buf_a[0] } else { buf_b[0] };
    if capture {
        nodes.sort_by(|a, b| a.step.cmp(&b.step).then(a.up_moves.cmp(&b.up_moves)));
    }
    TreeResult {
        price,
        step1,
        step2,
        u,
        d,
        nodes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::derivatives::black_scholes::bsm_price;
    use crate::derivatives::types::BsmParams;

    #[test]
    fn european_near_bsm() {
        let p = CrrParams::atm_one_year(100.0, 0.05, 0.20, 500, ExerciseStyle::European);
        let tree = crr_price(p, OptionType::Call).unwrap();
        let bsm = bsm_price(BsmParams::atm_one_year(100.0, 0.05, 0.20), OptionType::Call).unwrap();
        assert!((tree - bsm).abs() < 0.05, "tree={tree} bsm={bsm}");
    }

    #[test]
    fn american_put_ge_european() {
        let base = CrrParams::new(
            100.0,
            100.0,
            1.0,
            0.05,
            0.0,
            0.25,
            100,
            ExerciseStyle::American,
        );
        let am = crr_price(base, OptionType::Put).unwrap();
        let eu = crr_price(base.with_style(ExerciseStyle::European), OptionType::Put).unwrap();
        assert!(am + 1e-9 >= eu, "am={am} eu={eu}");
    }

    #[test]
    fn american_call_q0_near_european() {
        // With q=0, American call ≈ European (no early exercise optimally)
        let base = CrrParams::atm_one_year(100.0, 0.05, 0.2, 80, ExerciseStyle::American);
        let am = crr_price(base, OptionType::Call).unwrap();
        let eu = crr_price(base.with_style(ExerciseStyle::European), OptionType::Call).unwrap();
        assert!((am - eu).abs() < 1e-6);
    }

    #[test]
    fn american_call_with_dividend_ge_european() {
        // q > 0: American call can exceed European
        let base = CrrParams::new(
            100.0,
            100.0,
            1.0,
            0.05,
            0.08,
            0.25,
            120,
            ExerciseStyle::American,
        );
        let am = crr_price(base, OptionType::Call).unwrap();
        let eu = crr_price(base.with_style(ExerciseStyle::European), OptionType::Call).unwrap();
        assert!(am + 1e-9 >= eu, "am={am} eu={eu}");
    }

    #[test]
    fn iv_round_trip_american_put() {
        let p = CrrParams::new(
            100.0,
            100.0,
            1.0,
            0.05,
            0.0,
            0.30,
            80,
            ExerciseStyle::American,
        );
        let mkt = crr_price(p, OptionType::Put).unwrap();
        let iv = american_implied_vol(p, OptionType::Put, mkt).unwrap();
        assert!((iv - 0.30).abs() < 1e-3, "iv={iv}");
    }

    #[test]
    fn solution_nodes_small_n() {
        let p = CrrParams::atm_one_year(100.0, 0.05, 0.2, 3, ExerciseStyle::American);
        let sol = crr_solution(p, OptionType::Put).unwrap();
        assert!(!sol.nodes.is_empty());
        assert!(sol.price > 0.0);
        // Node count = sum_{k=0}^{N} (k+1) = (N+1)(N+2)/2
        assert_eq!(sol.nodes.len(), (3 + 1) * (3 + 2) / 2);
    }

    #[test]
    fn american_put_vol0_at_least_intrinsic() {
        let p = CrrParams::new(
            90.0,
            100.0,
            1.0,
            0.05,
            0.0,
            0.0,
            50,
            ExerciseStyle::American,
        );
        let am = crr_price(p, OptionType::Put).unwrap();
        assert!(
            am + 1e-12 >= 10.0,
            "american put σ=0 must be ≥ intrinsic 10, got {am}"
        );
        let eu = crr_price(p.with_style(ExerciseStyle::European), OptionType::Put).unwrap();
        assert!(am + 1e-12 >= eu);
    }

    #[test]
    fn rejects_zero_steps() {
        let mut p = CrrParams::atm_one_year(100.0, 0.05, 0.2, 1, ExerciseStyle::European);
        p.steps = 0;
        assert!(crr_price(p, OptionType::Call).is_err());
    }

    #[test]
    fn n1_delta_not_zero_for_otm_put() {
        // Regression: N=1 used to leave step-1 values at 0 → delta = 0 wrongly.
        let p = CrrParams::new(
            100.0,
            100.0,
            1.0,
            0.05,
            0.0,
            0.25,
            1,
            ExerciseStyle::European,
        );
        let g = crr_greeks(p, OptionType::Put).unwrap();
        assert!(
            g.delta < -0.05 && g.delta > -1.0,
            "N=1 put delta should be meaningfully negative, got {}",
            g.delta
        );
        assert_eq!(g.gamma, 0.0); // need N>=2 for tree gamma
    }

    #[test]
    fn delta_matches_finite_difference() {
        let p = CrrParams::atm_one_year(100.0, 0.05, 0.2, 80, ExerciseStyle::European);
        let g = crr_greeks(p, OptionType::Call).unwrap();
        let h = 0.05;
        let mut up = p;
        up.spot += h;
        let mut dn = p;
        dn.spot -= h;
        let fd = (crr_price(up, OptionType::Call).unwrap()
            - crr_price(dn, OptionType::Call).unwrap())
            / (2.0 * h);
        assert!(
            (g.delta - fd).abs() < 0.02,
            "tree delta {} vs fd {}",
            g.delta,
            fd
        );
    }

    #[test]
    fn gamma_nonnegative_call() {
        let p = CrrParams::atm_one_year(100.0, 0.05, 0.25, 60, ExerciseStyle::European);
        let g = crr_greeks(p, OptionType::Call).unwrap();
        assert!(g.gamma >= -1e-8, "gamma={}", g.gamma);
    }

    #[test]
    fn expiry_is_intrinsic() {
        let p = CrrParams::new(
            110.0,
            100.0,
            0.0,
            0.05,
            0.0,
            0.2,
            10,
            ExerciseStyle::American,
        );
        assert!((crr_price(p, OptionType::Call).unwrap() - 10.0).abs() < 1e-12);
        assert!(crr_price(p, OptionType::Put).unwrap().abs() < 1e-12);
    }

    #[test]
    fn american_iv_rejects_below_intrinsic() {
        let p = CrrParams::new(
            90.0,
            100.0,
            0.5,
            0.05,
            0.0,
            0.2,
            40,
            ExerciseStyle::American,
        );
        // Intrinsic put = 10; mid 5 is impossible
        assert!(american_implied_vol(p, OptionType::Put, 5.0).is_err());
    }

    #[test]
    fn large_n_solution_omits_nodes() {
        let p = CrrParams::atm_one_year(100.0, 0.05, 0.2, 50, ExerciseStyle::European);
        let sol = crr_solution(p, OptionType::Call).unwrap();
        assert!(sol.nodes.is_empty());
        assert!(sol.price > 0.0);
    }

    #[test]
    fn rejects_impossible_risk_neutral_prob() {
        // Huge rate vs tiny vol and few steps can push p* outside [0,1]
        let p = CrrParams::new(
            100.0,
            100.0,
            1.0,
            5.0, // absurd continuous rate
            0.0,
            0.01,
            2,
            ExerciseStyle::European,
        );
        assert!(crr_price(p, OptionType::Call).is_err());
    }
}

#[cfg(test)]
mod nonfinite_result_tests {
    use super::*;

    fn nonfinite<T: std::fmt::Debug>(result: FinanceResult<T>, expected: &str) {
        match result {
            Err(FinanceError::NonFinite { field, value }) => {
                assert_eq!(field, expected);
                assert!(!value.is_finite());
            }
            other => panic!("expected non-finite {expected}, got {other:?}"),
        }
    }

    #[test]
    fn rejects_infinite_crr_prices() {
        for steps in [1, 2, 13] {
            let p = CrrParams::new(
                90.0,
                100.0,
                1.0,
                -1000.0,
                -1000.0,
                0.2,
                steps,
                ExerciseStyle::European,
            );
            for style in [ExerciseStyle::European, ExerciseStyle::American] {
                let p = p.with_style(style);
                assert_eq!(
                    crr_price(p, OptionType::Put),
                    Err(FinanceError::NonFinite {
                        field: "crr_price",
                        value: f64::INFINITY
                    })
                );
                nonfinite(
                    ValidatedCrr::new(p).unwrap().price(OptionType::Put),
                    "crr_price",
                );
                let state = CrrState::new(p, OptionType::Put).unwrap();
                nonfinite(state.price(), "crr_price");
                nonfinite(crr_solution(p, OptionType::Put), "crr_price");
                nonfinite(crr_price(p, OptionType::Call), "crr_price");
            }
        }
    }

    #[test]
    fn rejects_nan_zero_volatility_crr_prices() {
        let p = CrrParams::new(
            100.0,
            100.0,
            1.0,
            -1000.0,
            -1000.0,
            0.0,
            2,
            ExerciseStyle::European,
        );
        for option_type in [OptionType::Call, OptionType::Put] {
            let err = crr_price(p, option_type).unwrap_err();
            assert!(matches!(
                err,
                FinanceError::NonFinite { field: "crr_price", value } if value.is_nan()
            ));
            nonfinite(crr_solution(p, option_type), "crr_price");
        }
    }

    #[test]
    fn rejects_nonfinite_greeks_with_finite_crr_prices() {
        // The upper volatility bump overflows the upward tree move, but the base price is finite.
        let p = CrrParams::new(
            1e-300,
            1e-300,
            1.0,
            0.0,
            0.0,
            705.0,
            1,
            ExerciseStyle::European,
        );
        assert!(crr_price(p, OptionType::Call).unwrap().is_finite());
        nonfinite(crr_greeks(p, OptionType::Call), "crr_greeks.vega");
        nonfinite(
            ValidatedCrr::new(p).unwrap().greeks(OptionType::Call),
            "crr_greeks.vega",
        );
        let state = CrrState::new(p, OptionType::Call).unwrap();
        nonfinite(state.greeks(), "crr_greeks.vega");

        let q = CrrParams {
            time_years: 1e307,
            ..CrrParams::atm_one_year(100.0, 0.0, 1e-153, 3, ExerciseStyle::European)
        };
        assert!(crr_price(q, OptionType::Call).unwrap().is_finite());
        nonfinite(crr_greeks(q, OptionType::Call), "crr_greeks.vega");
        nonfinite(crr_solution(q, OptionType::Call), "crr_greeks.vega");

        let with_many = CrrParams { steps: 13, ..q };
        nonfinite(crr_solution(with_many, OptionType::Call), "crr_greeks.vega");
    }

    #[test]
    fn preserves_finite_crr_limiting_cases() {
        let extreme = CrrParams::new(
            90.0,
            100.0,
            0.0,
            -1000.0,
            -1000.0,
            0.2,
            2,
            ExerciseStyle::American,
        );
        assert_eq!(crr_price(extreme, OptionType::Put).unwrap(), 10.0);
        let g = crr_greeks(extreme, OptionType::Put).unwrap();
        assert_eq!((g.delta, g.gamma, g.vega), (-1.0, 0.0, 0.0));

        let zero = CrrParams::atm_one_year(100.0, 0.0, 0.0, 2, ExerciseStyle::European);
        assert_eq!(crr_price(zero, OptionType::Call).unwrap(), 0.0);

        // Captured limiting stock values can overflow while a put's price and Greeks stay finite.
        let high = CrrParams::atm_one_year(100.0, 0.0, 1000.0, 2, ExerciseStyle::European);
        let sol = crr_solution(high, OptionType::Put).unwrap();
        assert_eq!(sol.price, 100.0);
        assert!(sol.nodes.iter().any(|n| n.stock.is_infinite()));

        let p = CrrParams::atm_one_year(100.0, 0.05, 0.2, 10, ExerciseStyle::American);
        let sol = crr_solution(p, OptionType::Put).unwrap();
        assert_eq!(sol.price, crr_price(p, OptionType::Put).unwrap());
        assert_eq!(sol.greeks, crr_greeks(p, OptionType::Put).unwrap());
        assert!(sol.price.is_finite());
    }
    #[test]
    fn tree_implied_vol_keeps_internal_evaluations() {
        // The supplied volatility gives a non-finite call price, but IV searches other volatilities.
        let p = CrrParams::new(
            100.0,
            100.0,
            1.0,
            0.0,
            0.0,
            1000.0,
            2,
            ExerciseStyle::European,
        );
        assert!(!price_unchecked(p, OptionType::Call).0.is_finite());
        let base = CrrParams { vol: 0.3, ..p };
        let market = crr_price(base, OptionType::Call).unwrap();
        assert!((tree_implied_vol(p, OptionType::Call, market).unwrap() - 0.3).abs() < 1e-6);
        assert!((american_implied_vol(p, OptionType::Call, market).unwrap() - 0.3).abs() < 1e-6);
    }
}
