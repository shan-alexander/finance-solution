# finance-solution 0.6.0 — review follow-through

Working list from the principal-engineer crate review. Status: `done` / `wontfix` / `open`.

## Correctness (must ship)

- [x] CRR American σ=0 skipped early exercise (`src/derivatives/crr.rs`)
- [x] Black ’76 theta used −rV instead of +rV (F held fixed)
- [x] Continuous APR ↔ EAR wrong for negative rates (`src/convert_rate.rs`)
- [x] `rate(n=0, pv, fv=0)` returned −1.0 before Unsolvable
- [x] `net_present_value_schedule` discounted each CF at an independent spot rate (not a forward path)
- [x] `present_value_annuity_accumulator` due ≠ closed-form due
- [x] `future_value_annuity_solution` PV was lump-sum of FV, not annuity PV
- [x] `present_value_annuity_solution` FV was lump-sum of PV, not annuity FV
- [x] CRR IV / vega path clamped p\* after public path errored
- [x] `convert_apr_to_ear` could yield NaN when `1 + apr/n < 0`

## API / idioms

- [x] Crate-level `#![allow(dead_code)]` removed
- [x] Dropped `pub use float_cmp` / `pub use num_format`
- [x] Added `finance_solution::prelude` (teaching glob); crate-root glob kept for 0.6 compatibility
- [x] Series types `Deref` to `[T]`, not `Vec<T>`
- [x] `PaymentSolution` / `PaymentSeries` no longer Deref-as-inheritance (explicit `AsRef` + getters)
- [x] Removed `log::warn` from valid math paths
- [x] `FinanceError::InvalidPrice` for non-positive prices; `LengthMismatch` for beta/correlation
- [x] `PeriodLength::new_const` docs (assert always panics, not release-stores-0)
- [x] BSM theta/charm docs: calendar ∂V/∂t and dΔ/dt, not ∂/∂T with a flipped minus
- [x] `max_drawdown` / Ulcer comments: drawdown is a **positive** fraction
- [x] `TvmSolution::*_vary_compounding_periods` uses discrete compounding for n-period rows
- [x] `present_value_schedule` treats zero FV via `== 0.0`, not `!is_normal()` (subnormals)
- [x] Brent sign test uses signs, not `fa * fb`
- [x] `ta::ring` is crate-private
- [x] `ValidatedBsm` / `ValidatedCrr` / `ValidatedBlack76` / `ValidatedGk` call unchecked kernels
- [x] `CrrState` live wrapper (parity with BsmState)
- [x] Close must lie in `[low, high]` for H/L/C bars
- [x] `simple_return` requires strictly positive start (and finite end)
- [x] `*_last` TA helpers validate empty series
- [x] Sharpe annualized helper on `PricePathSolution` (`sharpe_ratio_annualized`)

## Data-oriented / layout

- [x] CRR ping-pong two buffers; stock via `exp((2j−n)σ√Δt)` not `powi`
- [x] KAMA ER without per-bar `Vec` (ring chronological index)
- [x] `ipmt` / `ppmt` / `cumipmt` / `cumprinc` walk a scalar recurrence (no formula-string series)
- [x] PV teaching series: push then reverse (no `insert(0)`)
- [x] `initialized_vector` / `repeating_vec!` → `vec![v; n]`
- [x] Keltner batch = `KeltnerState` (same path as stream)
- [x] `RingF64` periodic sum resync

## Documented, not formula-churned this release

- [x] ADX first-bar DM=0 / DX holes — documented (Wilder seed includes bar 0)
- [x] RVOL includes current bar — already documented
- [x] Supertrend / SAR first-bar conventions — already documented as platform-dependent
- [x] Sortino uses full-series `n−1` — already documented
- [x] `norm_cdf` A&S 26.2.17 (~1e-7) — documented; Hart/erfc is a later upgrade
- [x] `Vec<Option<f64>>` TA columns — warmup honesty over SoA; revisit if we add million-bar batch kernels
- [x] `Into<f64> + Copy` on TVM money — kept for integer literals; `bool` still converts; newtypes stay additive (see below)

## New work in this pass

- [x] GMMA (Guppy Multiple Moving Average) — `stocks::ta`
- [x] IBKR TWS Advanced Charts indicator roadmap (`ROADMAP.md`)
- [x] Wave Ichimoku + A/D family — Ichimoku, Acc/Dist, CMF, Chaikin Osc, Force Index
- [x] Wave oscillators, extra averages, cycle/trend, and remaining in-scope TWS studies
- [x] Rebased onto master PRs #9 / #10; `ValidatedBlack76` / `ValidatedCrr` / `CrrState` keep the non-finite result checks

## Explicitly deferred (pre-1.0, not silent)

- [ ] Replace `T: Into<f64> + Copy` money args with a sealed `FinanceFloat` (excludes `bool`) — 0.7
- [ ] Thread `Rate` / `Money` / `Periods` into TVM free functions — 0.7+ additive overloads
- [ ] Slim crate-root glob so only `prelude` star-imports — 0.7 (doctest churn)
- [ ] Balloon-loan payment **series** (scalar PMT already uses FV; series still empty when FV ≠ 0)
- [ ] Excel `NPER` type=1 parity vs current due formula
- [ ] Hart / `erfc` normal CDF
- [ ] TA SoA dense columns + validity mask for SIMD batch
- [x] Remaining IBKR TWS studies (see `ROADMAP.md`; Volume Profile stays out of scope)
