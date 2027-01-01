//! Technical analysis indicators on price / volume series.
//!
//! **Scope of this module:** pure **batch** building blocks a quant *engine* or notebook
//! consumes. This crate does **not** run an event loop, subscribe to market data, or own
//! portfolio state. See the crate README (“Quant pattern” and “Why not a streaming engine?”).
//!
//! # Layers (performance)
//!
//! | Layer | API | Cost class | Use |
//! |-------|-----|------------|-----|
//! | **Config** | `*Params` / `Validated*` (`Copy`) | O(1) validate once | Build at startup / `const` |
//! | **Hot path (batch)** | `sma`, `ema`, `stochastics`, `macd`, … | O(n) pure math, no `String` | Research, backtests |
//! | **Hot path (live)** | `SmaState` / `StochState` / … `push` / `push_bars` | O(1) / amortized O(1) per bar | Streaming payloads |
//! | **Solution** | `*_solution` | O(n) + formulas + tables | Teaching, audit, observability |
//!
//! # Quant ergonomics — recommended pattern (`const` + validate + `.compute`)
//!
//! Production code should **not** invent a new parameter list on every bar. Define the
//! indicator variation once, validate once, reuse forever:
//!
//! ```
//! use finance_solution::stocks::ta::{
//!     StochasticParams, ValidatedStochastic,
//!     MacdParams, ValidatedMacd,
//!     BollingerParams, ValidatedBollinger,
//! };
//!
//! // --- Strategy knobs (module-level const packs) ---
//! const FAST_STOCH_9_3: StochasticParams = StochasticParams::fast(9, 3);
//! const MACD_12_26_9: MacdParams = MacdParams::standard();
//! const BB_20_2: BollingerParams = BollingerParams::standard();
//!
//! // --- Startup: O(1) validation ---
//! let stoch = ValidatedStochastic::new(FAST_STOCH_9_3).unwrap();
//! let macd_eng = ValidatedMacd::new(MACD_12_26_9).unwrap();
//! let bb = ValidatedBollinger::new(BB_20_2).unwrap();
//!
//! // --- Hot path: many symbols / many days ---
//! # let high = [11.0_f64, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0];
//! # let low  = [10.0, 10.5, 11.0, 11.5, 12.0, 12.5, 13.0, 13.5, 14.0, 14.5];
//! # let close= [10.5, 11.5, 12.5, 13.5, 14.5, 15.5, 16.5, 17.5, 18.5, 19.5];
//! # let closes: Vec<f64> = (1..=40).map(|x| 100.0 + x as f64 * 0.1).collect();
//! let kd = stoch.compute(&high, &low, &close).unwrap();
//! let m = macd_eng.compute(&closes).unwrap();
//! let bands = bb.compute(&closes).unwrap();
//! assert_eq!(kd.k.len(), high.len());
//! assert_eq!(m.macd.len(), closes.len());
//! assert_eq!(bands.middle.len(), closes.len());
//! ```
//!
//! **Why this shape?**
//!
//! 1. **Clarity** — `FAST_STOCH_9_3` documents the strategy; no magic positional args.
//! 2. **Safety** — period=0 fails at `new`, not mid-batch.
//! 3. **Speed** — validation is noise vs O(n) windows (see Criterion suite D).
//! 4. **Variations** — Fast(9,3), Full(14,3,3), MACD(8,17,9) are just different `const` packs
//!    on the **same** functions — no combinatorial API explosion.
//!
//! Free functions (`stochastics(...)`, `macd(...)`, …) remain for scripts and doctests.
//!
//! # Warm-up policy
//!
//! Output length equals input length. Bars before a window is full are [`None`].
//! Solution tables print warm-up as `n/a`.
//!
//! # Indicators
//!
//! | Indicator | Params / presets | Series | Solution + table |
//! |-----------|------------------|--------|------------------|
//! | SMA / EMA / WMA / HMA | `period` | [`sma`], [`ema`], [`wma`], [`hma`] (+ `*State`) | — |
//! | GMMA | [`GmmaParams::standard`] (3–15 / 30–60) | [`gmma`] | — |
//! | Ichimoku | [`IchimokuParams::standard`] (9,26,52,26) | [`ichimoku`] | [`ichimoku_solution`] |
//! | RMA / DEMA / TEMA / KAMA | period / [`KamaParams`] | [`rma`], [`dema`], [`tema`], [`kama`] | — |
//! | Stochastic | [`StochasticParams::fast`] / [`full`](StochasticParams::full) | [`stochastics`] | [`stochastics_solution`] |
//! | MACD | [`MacdParams::standard`] (12,26,9) | [`macd`] | [`macd_solution`] |
//! | Bollinger | [`BollingerParams::standard`] (20,2, sample stdev) | [`bollinger`] | [`bollinger_solution`] |
//! | Keltner | [`KeltnerParams::standard`] (20,10,2) | [`keltner`] | [`keltner_solution`] |
//! | Donchian | [`DonchianParams::period_20`] | [`donchian`] | [`donchian_solution`] |
//! | VWAP | [`VwapParams::cumulative_typical`] | [`vwap`] | [`vwap_solution`] |
//! | RVOL | [`RvolParams::days_20`] | [`rvol`] | [`rvol_solution`] |
//! | RSI | [`RsiParams::period_14`] | [`rsi`] | [`rsi_solution`] |
//! | ATR | [`AtrParams::period_14`] | [`atr`] | [`atr_solution`] |
//! | LinReg | [`LinRegParams::period_20`] | [`linear_regression`] | [`linear_regression_solution`] |
//! | Williams %R | [`WillrParams::period_14`] | [`willr`] | [`willr_solution`] |
//! | OBV | [`ObvParams::default_pack`] | [`obv`] | [`obv_solution`] |
//! | A/D | [`AdParams::default_pack`] | [`ad`] | [`ad_solution`] |
//! | CMF | [`CmfParams::period_20`] | [`cmf`] | [`cmf_solution`] |
//! | Chaikin Osc | [`ChaikinOscParams::standard`] (3,10) | [`chaikin_oscillator`] | [`chaikin_oscillator_solution`] |
//! | Force Index | [`ForceIndexParams::period_13`] | [`force_index`] | [`force_index_solution`] |
//! | StochRSI | [`StochRsiParams::standard`] (14,14,3,3) | [`stoch_rsi`] | [`stoch_rsi_solution`] |
//! | TSI | [`TsiParams::standard`] (25,13,13) | [`tsi`] | [`tsi_solution`] |
//! | CMO | [`CmoParams::period_14`] | [`cmo`] | [`cmo_solution`] |
//! | PPO / APO | [`PpoParams::standard`] (12,26,9) | [`ppo`], [`apo`] | [`ppo_solution`], [`apo_solution`] |
//! | RMI | [`RmiParams::standard`] (20,5) | [`rmi`] | [`rmi_solution`] |
//! | Connors RSI | [`ConnorsRsiParams::standard`] (3,2,100) | [`connors_rsi`] | [`connors_rsi_solution`] |
//! | ALMA | [`AlmaParams::standard`] (9, 0.85, 6) | [`alma`] | — |
//! | McGinley | [`McGinleyParams::period_14`] | [`mcginley`] | — |
//! | Envelope | [`EnvelopeParams::standard`] (SMA 20 ± 2.5%) | [`envelope`] | [`envelope_solution`] |
//! | BB Width | [`BollingerParams::standard`] | [`bb_width`] | [`bb_width_solution`] |
//! | MA crossover | [`MaCrossParams::standard`] (SMA 10/30) | [`ma_crossover`] | [`ma_crossover_solution`] |
//! | Coppock | [`CoppockParams::standard`] (10,14,11) | [`coppock`] | [`coppock_solution`] |
//! | DPO | [`DpoParams::period_20`] | [`dpo`] | [`dpo_solution`] |
//! | ZigZag | [`ZigZagParams::percent_5`] | [`zigzag`] | [`zigzag_solution`] |
//! | Elder-Ray | [`ElderRayParams::period_13`] | [`elder_ray`] | [`elder_ray_solution`] |
//! | KST | [`KstParams::standard`] | [`kst`] | [`kst_solution`] |
//! | Choppiness | [`ChoppinessParams::period_14`] | [`choppiness`] | [`choppiness_solution`] |
//! | CCI | [`CciParams::period_20`] | [`cci`] | [`cci_solution`] |
//! | ADX / DI / DX | [`AdxParams::period_14`] | [`adx`] | [`adx_solution`] |
//! | MOM / ROC / ROCP | [`MomParams::period_10`] | [`mom`], [`roc`], [`rocp`] | [`mom_solution`] |
//! | MFI | [`MfiParams::period_14`] | [`mfi`] | [`mfi_solution`] |
//! | Supertrend | [`SupertrendParams::standard`] | [`supertrend`] | [`supertrend_solution`] |
//! | Parabolic SAR | [`SarParams::standard`] | [`sar`] | [`sar_solution`] |
//! | TR / NATR | [`true_range_series`], [`natr`] | | — / via ATR |
//! | AO / AC | [`AcceleratorParams::standard`] (5,34,5) | [`awesome_oscillator`], [`accelerator`] | [`accelerator_solution`] |
//! | ASI / SI | [`AsiParams::limit_3`] | [`asi`], [`swing_index_series`] | [`asi_solution`] |
//! | Intraday Intensity / % | [`IntradayIntensityParams::period_21`] | [`intraday_intensity`], [`intraday_intensity_pct`] | [`intraday_intensity_solution`], [`intraday_intensity_pct_solution`] |
//! | Ease of Movement | [`EomParams::period_14`] | [`ease_of_movement`] | [`ease_of_movement_solution`] |
//! | Pivot Points | [`PivotParams::traditional`] | [`pivot_points`] | [`pivot_points_solution`] |
//! | 52-week High/Low | [`HighLow52Params::period_252`] | [`high_low_52`] | [`high_low_52_solution`] |
//! | Rolling correlation | [`RollingCorrParams::period_20`] | [`rolling_correlation`] | [`rolling_correlation_solution`] |
//!
//! # Incremental / streaming state (live bars)
//!
//! For tick/5s/1m **payloads**, use `*State` types: `push` one bar at a time, `push_bars` for
//! multi-bar messages, or `from_history` then only push live updates. See [`state`] module docs
//! and the README quant-engine sketch. **You** call `reset()` on VWAP when your calendar says so.
//!
//! **Every public TA indicator has a matching `*State`**. Running *all* of them on one symbol
//! each 5s bar is supported: hold one struct of states per symbol and call `push` sequentially.
//! That is **caller-owned composition** (and multi-symbol parallelism is caller-side `rayon`).
//! The crate does **not** ship a multi-indicator “run everything” engine.
//!
//! Hot-window slides (after warm-up): SMA/EMA/WMA/HMA/BB/LinReg/RSI/ATR/OBV/ADX/… are O(1);
//! Stoch/WillR HH/LL and Donchian max/min are **amortized O(1)** via monotonic deques.
//!
//! Conventions worth knowing:
//!
//! - **Stochastic flat window** (HH == LL): carry previous raw %K, else 50.
//! - **Williams %R flat window**: carry previous %R, else −50.
//! - **Bollinger stdev**: [`StdevKind::Sample`] (`n−1`) default; optional population (`n`).
//! - **Batch = stream path:** free functions / `Validated*::compute` route through the same
//!   `*State` machines as live `push` (parity by construction).

pub mod accelerator;
pub mod ad;
pub mod advanced_ma;
pub mod adx;
pub mod alma;
pub mod asi;
pub mod atr;
pub mod bb_width;
pub mod bollinger;
pub mod cci;
pub mod chaikin;
pub mod choppiness;
pub mod cmf;
pub mod cmo;
pub mod common;
pub mod connors_rsi;
pub mod coppock;
pub mod donchian;
pub mod dpo;
pub mod elder_ray;
pub mod envelope;
pub mod eom;
pub mod force_index;
pub mod gmma;
pub mod high_low_52;
pub mod ichimoku;
pub mod intraday_intensity;
pub mod keltner;
pub mod kst;
pub mod linear_regression;
pub mod ma_crossover;
pub mod macd;
pub mod mcginley;
pub mod mfi;
pub mod momentum;
pub mod moving_average;
pub mod obv;
pub mod pivots;
pub mod ppo;
#[cfg(test)]
mod proptests;
mod ring;
pub mod rmi;
pub mod rolling_corr;
pub mod rsi;
pub mod rvol;
pub mod sar;
pub mod state;
pub mod stoch_rsi;
pub mod stochastic;
pub mod supertrend;
pub mod tsi;
pub mod vwap;
pub mod willr;
pub mod zigzag;

#[doc(inline)]
pub use accelerator::*;
#[doc(inline)]
pub use ad::*;
#[doc(inline)]
pub use advanced_ma::*;
#[doc(inline)]
pub use adx::*;
#[doc(inline)]
pub use alma::*;
#[doc(inline)]
pub use asi::*;
#[doc(inline)]
pub use atr::*;
#[doc(inline)]
pub use bb_width::*;
#[doc(inline)]
pub use bollinger::*;
#[doc(inline)]
pub use cci::*;
#[doc(inline)]
pub use chaikin::*;
#[doc(inline)]
pub use choppiness::*;
#[doc(inline)]
pub use cmf::*;
#[doc(inline)]
pub use cmo::*;
#[doc(inline)]
pub use common::StdevKind;
#[doc(inline)]
pub use connors_rsi::*;
#[doc(inline)]
pub use coppock::*;
#[doc(inline)]
pub use donchian::*;
#[doc(inline)]
pub use dpo::*;
#[doc(inline)]
pub use elder_ray::*;
#[doc(inline)]
pub use envelope::*;
#[doc(inline)]
pub use eom::*;
#[doc(inline)]
pub use force_index::*;
#[doc(inline)]
pub use gmma::*;
#[doc(inline)]
pub use high_low_52::*;
#[doc(inline)]
pub use ichimoku::*;
#[doc(inline)]
pub use intraday_intensity::*;
#[doc(inline)]
pub use keltner::*;
#[doc(inline)]
pub use kst::*;
#[doc(inline)]
pub use linear_regression::*;
#[doc(inline)]
pub use ma_crossover::*;
#[doc(inline)]
pub use macd::*;
#[doc(inline)]
pub use mcginley::*;
#[doc(inline)]
pub use mfi::*;
#[doc(inline)]
pub use momentum::*;
#[doc(inline)]
pub use moving_average::*;
#[doc(inline)]
pub use obv::*;
#[doc(inline)]
pub use pivots::*;
#[doc(inline)]
pub use ppo::*;
#[doc(inline)]
pub use rmi::*;
#[doc(inline)]
pub use rolling_corr::*;
#[doc(inline)]
pub use rsi::*;
#[doc(inline)]
pub use rvol::*;
#[doc(inline)]
pub use sar::*;
#[doc(inline)]
pub use state::*;
#[doc(inline)]
pub use stoch_rsi::*;
#[doc(inline)]
pub use stochastic::*;
#[doc(inline)]
pub use supertrend::*;
#[doc(inline)]
pub use tsi::*;
#[doc(inline)]
pub use vwap::*;
#[doc(inline)]
pub use willr::*;
#[doc(inline)]
pub use zigzag::*;
