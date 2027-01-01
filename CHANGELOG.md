# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Planned (later)

- BAW / other American approximations
- Optional PDE / Monte Carlo
- Futures linear fair-value / basis helpers
- More risk / portfolio helpers as needed

## [0.6.0] — 2026-12-31

Correctness, API hygiene, CRR layout, GMMA, and IBKR TWS Advanced Charts coverage, rebased onto 0.5.2 plus the Black ’76 / Garman–Kohlhagen / CRR non-finite result checks. See `temp_fix.md` for the review follow-through list and `ROADMAP.md` for indicator coverage.

### Fixed

- American CRR at σ=0 now takes `max(european, intrinsic)` (early exercise)
- Black ’76 calendar theta uses `+rV` with F held fixed (was `−rV`)
- `net_present_value_schedule` discounts along the product of period rates (forward curve)
- Annuity-due accumulator matches the closed form
- Annuity solution structs store the matching annuity PV/FV (not a lump-sum of the other)
- CRR IV no longer clamps p\*; illegal probes return NaN
- `convert_apr_to_ear` errors when `1 + APR/n < 0`
- NPV schedule discounting at **-100%** still reports `FinanceError::InvalidRate` on the forward curve
- Brent sign test uses signs, not `fa * fb`
- `present_value_schedule` treats zero FV as `== 0.0`, not `!is_normal()`
- Close must lie in `[low, high]` on H/L/C bars
- `simple_return` / `log_return` use `FinanceError::InvalidPrice`
- Black ’76, Garman–Kohlhagen, and CRR public price / Greeks / solution paths reject NaN or infinite computed results (`FinanceError::NonFinite`)

### Changed

- CRR tree: ping-pong two buffers; stock via `exp((2j−n)σ√Δt)`
- Keltner batch = `KeltnerState` (same path as stream)
- Series types `Deref` to `[T]`, not `Vec<T>`
- `PaymentSolution` / `PaymentSeries`: explicit getters / `AsRef` (no Deref-as-inheritance)
- `ipmt` / `ppmt` / `CUM*` walk a scalar recurrence (no formula-string series)
- Removed crate-level `#![allow(dead_code)]` and `pub use float_cmp` / `num_format`
- Removed `log::warn` from valid math; dropped unused `log` dependency
- `TvmSolution::*_vary_compounding_periods` uses discrete compounding for n-period rows
- `ta::ring` is crate-private
- `ValidatedBsm` / `ValidatedCrr` / `ValidatedBlack76` call unchecked kernels after construction, then still reject non-finite computed prices and Greeks

### Added

- `finance_solution::prelude`
- `FinanceError::InvalidPrice`
- `CrrState`
- GMMA (`gmma` / `GmmaState` / `GmmaParams::standard`)
- Ichimoku Cloud (`ichimoku` / `IchimokuState` / `IchimokuParams::standard`)
- Accumulation/Distribution, Chaikin Money Flow, Chaikin Oscillator, Force Index
- Oscillators: StochRSI, TSI, CMO, PPO/APO, RMI, Connors RSI
- Extra averages: ALMA, McGinley Dynamic, envelopes, Bollinger Band Width, MA crossover helper
- Cycle / trend: Coppock, DPO, ZigZag, Elder-Ray, KST, Choppiness Index
- Remaining TWS studies: Awesome/Accelerator, ASI, Intraday Intensity/%, Ease of Movement, Pivot Points, 52-week High/Low, rolling correlation
- `PricePathSolution::sharpe_ratio_annualized`
- `ROADMAP.md` — IBKR TWS Advanced Charts indicator coverage

## [0.5.2] — 2026-12-30

Correctness and hardening release on top of 0.5.1. Public math remains **Result-only**. Existing successful results are unchanged except where 0.5.1 returned a wrong or non-finite value.

### Added

- **`TvmSolution::series_checked` / `TvmScheduleSolution::series_checked`** — fallible, bounded series materialization (`max_periods`) so extreme period counts return `FinanceError::InvalidPeriod` instead of aborting
- **`TvmSolution::present_value_vary_compounding_periods_checked` / `future_value_vary_compounding_periods_checked`** — fallible compounding-period scenarios; existing unchecked methods keep their output and panic behavior

### Fixed

- Continuous APR ↔ EAR conversion for **negative rates** (`apr_continuous`, `ear_continuous`)
- `rate` / `periods`: `fv = 0` with `n = 0`, and continuous compounding to `fv = 0`, now return `Unsolvable` instead of a spurious `-1.0` / `1.0`
- Rate conversions that overflow to infinity now return `FinanceError::NonFinite`
- `periods_solution` rejects whole-period counts above `u32::MAX` instead of saturating
- Periodic discounting at **-100%** reports `FinanceError::InvalidRate` (same classification as payment / annuity)
- `bsm_price`, `bsm_greeks`, `bsm_cross_greeks`, and related BSM / Garman–Kohlhagen paths reject NaN or infinite computed results

### Changed

- CI / MSRV: committed `Cargo.lock`; Criterion dev-dependency `0.8` → `0.5` so the Rust 1.70 job can resolve

## [0.5.1] — 2026-08-12

### Changed

- crates.io / package **description** polish (readable TA keyword grouping)
- README current-status line for **0.5.1**

No API changes vs 0.5.0.

## [0.5.0] — 2026-08-12

**Wave A desk-critical TA breadth.** Additive only: new indicators + helpers. Result-only public math unchanged. MSRV 1.70.

### Added

**Momentum / oscillators**

- **Williams %R** — `willr` / `WillrState` / `willr_solution` (sliding HH/LL, amortized O(1))
- **CCI** — `cci` / `CciState` / `cci_solution` (typical price, 0.015·MD; flat → `None`)
- **MOM / ROC / ROCP** — `mom` / `roc` / `rocp` / `MomState` / `mom_solution`

**Trend strength / trailing**

- **ADX / +DI / −DI / DX** — `adx` / `AdxState` / `adx_solution` (Wilder)
- **Supertrend** — `supertrend` / `SupertrendState` / `supertrend_solution` (ATR × mult; ±1 direction)
- **Parabolic SAR** — `sar` / `SarState` / `sar_solution` (start/increment/maximum)

**Volume**

- **OBV** — `obv` / `ObvState` / `obv_solution`
- **MFI** — `mfi` / `MfiState` / `mfi_solution`

**Volatility helpers**

- **`true_range_series`** — per-bar TR
- **NATR** — `natr` / `NatrState` (`100 * ATR / close`)

**Quality**

- Unit tests + batch ↔ stream proptests for Wave A
- Re-exports from `stocks` / `stocks::ta`; README / crate docs updated

**Wave B averages (also in 0.5.0)**

- **RMA / Wilder / SMMA** — `rma` / `RmaState`
- **DEMA** — `dema` / `DemaState`
- **TEMA** — `tema` / `TemaState`
- **KAMA** — `kama` / `KamaState` / `KamaParams::standard` (10, 2, 30)

**Risk helpers (Wave S1)**

- **CAGR** — `cagr_from_prices`, `cagr_from_prices_periods`
- **Calmar** — `calmar_ratio`, `calmar_ratio_periods`
- **Ulcer index** — `ulcer_index`
- **Pearson correlation** — `correlation`
- **Information ratio** — `information_ratio`
- **Trade stats** — `win_rate`, `profit_factor`, `expectancy`

## [0.4.2] — 2026-08-12

Performance and API-coherence release: same public indicator/derivative set as 0.4.1, with **faster streaming TA** and **batch = stream** math paths. **No** dual panicking / `try_*` public math.

### Changed

**TA hot windows (after warm-up)**

- **WMA / HMA:** O(1) sliding weighted sum (`W' = W − Σ + n·p_new`)
- **Bollinger:** O(1) via running `Σ` / `Σx²` (sample or population stdev)
- **LinReg:** O(1) sufficient stats (`Σy`, `Σxy`, `Σy²`; fixed `x = 0..N−1`)
- **Stoch** HH/LL and **Donchian** max/min: **amortized O(1)** monotonic deques
- **`RingF64`:** `push` returns evicted oldest; `oldest()` helper for slides

**Batch = stream**

- Free functions / `Validated*::compute` for Stoch, Bollinger, MACD, RVOL, VWAP (and already state-backed SMA/EMA/WMA/HMA, RSI, ATR, LinReg, Donchian) route through the same `*State` machines as live `push`
- **`MacdState::push_detail` / `push_bars_detail` / `MacdBarOutput`:** per-line warm-up (MACD before signal) for batch parity

### Added

- Criterion **`algo_hot_windows`**: before/after wallclock + parity gate  
  (`cargo bench --bench algo_hot_windows`)
- Criterion **`crr_tree_buffers`**: CRR alloc-per-layer vs ping-pong workspace experiment  
  (measured: no production win; crate CRR unchanged)  
  (`cargo bench --bench crr_tree_buffers`)
- README performance table (desk-scale multi-indicator framing)

### Docs

- `stocks::ta` / `state` / crate root: hot-window costs, batch=stream, multi-indicator caller composition
- Linear regression module: O(1) push documentation

## [0.4.1] — 2026-08-11

### Changed

- crates.io `categories`: `finance`, `mathematics` (valid slugs)
- Criterion harness renamed: `benches/my_benchmark.rs` → `benches/suite.rs` (`cargo bench --bench suite`)

## [0.4.0] — 2026-08-11

Additive derivatives models, TA indicators, solvers, and test depth. **No** dual panicking / `try_*` public math. Still a pure math library.

### Added

**European closed-form lane**

- **Cross Greeks (BSM):** `bsm_cross_greeks` / `BsmCrossGreeks` (vanna, volga, charm)
- **Black ’76** + **Garman–Kohlhagen** full stacks (price/greeks/IV/state/solution)
- Shared IV root-finder; Criterion **suite E** benches
- Examples: `closed_form_options`, `bsm_option`

**Trees / American**

- **CRR binomial:** `CrrParams`, `ExerciseStyle`, `crr_price` / `crr_greeks` / `crr_solution` (node tables for \(N\le 12\))
- **American IV:** `american_implied_vol` / `tree_implied_vol`
- Example: `crr_american`

**TA**

- **RSI** / **ATR** (Wilder) with `*State` and solutions
- **WMA** / **Hull HMA** (`wma` / `WmaState`, `hma` / `HmaState`)
- **Donchian channels** (`donchian` / `DonchianState`)
- **Rolling linear regression** (`linear_regression` / `LinRegState`: slope, angle, \(R^2\)) on any series
- Examples: `ta_rsi_atr`, `real_bars_ta_bsm` (GitHub OHLCV fixture)

**Solvers**

- **`brent_root`** — Brent’s method; used as implied-vol fallback after Newton–Raphson

**Quality**

- TVM identity proptests; expanded TA batch↔stream proptests
- CRR audit: N=1 Δ fix, same-tree Γ, reject illegal RN \(p^*\)
- Keltner uses shared Wilder ATR path

## [0.3.0] — 2026-08-11

Additive **European option math** and a real-bar demo joining underlier TA with BSM. **No** dual panicking / `try_*` public math. Still a pure math library (no feeds, chains, or order routing).

### Added

- **`derivatives` module (D1):**
  - European Black–Scholes–Merton `bsm_price`, `bsm_greeks` (Δ Γ Θ ν ρ), `bsm_terms`, `bsm_implied_vol`
  - Put–call parity residual, `intrinsic` / `time_value` / spot & forward moneyness
  - `BsmParams`, `ValidatedBsm`, `BsmSolution` teaching table, `BsmGreeks` desk helpers (`vega_per_vol_point`, `theta_per_calendar_day`)
  - `BsmState` for live `set_spot` / `set_vol` / `set_vol_from_price` / `set_time_years` updates
  - Deep `//!` docs: trading desk view + engineering wire-up (sync math, join with `stocks::ta`)
- **Examples:**
  - `cargo run --example bsm_option`
  - `cargo run --example real_bars_ta_bsm --release` — real 1m OHLCV under `examples/data/` (GitHub only; excluded from crates.io)
- **TA proptests:** MACD / Keltner last-value batch↔stream parity

### Design notes

- Option + underlier concurrency lives in **your** engine (`HashMap` of `BsmState`, optional `rayon` over strikes).

## [0.2.0] — 2026-08-10

Additive technical-analysis and domain-primitive surface for quant consumers. **No** dual panicking / `try_*` public math.

### Added

- **Domain newtypes:** `Rate`, `Periods`, `PeriodLength`, `PositivePrice`, `Money` (validated `new` → `FinanceResult`)
- **`stocks::ta` batch indicators:** SMA, EMA, Stochastic (fast/full params), MACD, Bollinger, Keltner (Wilder ATR), VWAP (cumulative/rolling + price source enums), RVOL
- **Params + `Validated*` + free functions + `*_solution` tables** for teaching (warm-up as `n/a`; deep `//!` docs with word problems and sample tables)
- **Incremental state machines** (live bars, not a market-data engine):
  - `SmaState`, `EmaState`, `StochState`, `MacdState`, `BollingerState`, `KeltnerState`, `VwapState`, `RvolState`
  - `new` / `from_history` / `push` / `push_bars` / `reset` (where applicable)
  - Batch ↔ stream parity unit tests + **proptest** random-path parity
- SMA/EMA **batch implemented via state** (single math path; `sma_last` / `ema_last` use state)
- Bollinger **`StdevKind`**: Sample (`n−1`, default) or Population (`n`)
- Stochastic **flat window** (HH==LL): carry previous raw %K, else 50
- Criterion **suite D** TA benches; README quant-engine sketch (per-symbol pipeline, caller-owned session reset)
- Example: `cargo run --example ta_indicators`

### Changed

- Fallible constructors use **`new` → `FinanceResult`** (not `try_new`), consistent with Result-only crate policy (`Schedule::new_*`, std `File::open` style)

### Design notes

- Streaming **state** is in scope; streaming **engine** (feeds, multi-symbol registry, calendars) is not — the quant app owns those and calls `reset()` / `from_history` as policy.

## [0.1.0] — 2026-08-10

First crates.io release of the Result-only API.

### Added

- Public math returns `FinanceResult` / `FinanceError` only (no dual panicking / `try_*` surface)
- TVM, cashflow, rate conversion, amortization (solution/series/tables + PPMT/IPMT/CUMPRINC/CUMIPMT)
- Doubling rules, equity price-path metrics (returns, vol, Sharpe, Sortino, beta, drawdowns)
- Domain-oriented docs, examples, Criterion benches for core TVM/cashflow
