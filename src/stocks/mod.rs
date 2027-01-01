//! Ordered **price-path** analytics (equities or any positive price series).
//!
//! # Layers
//!
//! | Layer | API | Purpose |
//! |-------|-----|---------|
//! | Scalars | [`simple_return`], [`volatility`], [`beta`], … | One-off metrics |
//! | Solution | [`price_path_solution`] | Summary stats + formulas for a full path |
//! | Series | [`PricePathSolution::series`] | Period detail (return, wealth, drawdown) |
//! | Tables | [`PricePathSeries::print_table`] | Terminal / copy-paste output |
//! | **TA** | [`ta`] — averages, oscillators, channels, Ichimoku, volume, cycle/trend studies + `*State` | Batch series + incremental push |
//!
//! # Error handling (v0.1+)
//!
//! Public scalars and [`price_path_solution`] return [`crate::FinanceResult`].
//! Empty series, non-positive prices, length mismatches, and zero volatility cases are
//! structured [`crate::FinanceError`] values — not panics.
//! Prefer composing with `?` when prices come from users or external data.
pub mod path;
pub mod returns;
pub mod risk;
pub mod ta;

#[doc(inline)]
pub use path::*;
#[doc(inline)]
pub use returns::*;
#[doc(inline)]
pub use risk::*;
// TA: re-export common entry points; full surface under `stocks::ta`.
#[doc(inline)]
pub use ta::{
    accelerator, accelerator_solution, ad, ad_solution, adx, adx_solution, alma, alma_last, apo,
    apo_solution, asi, asi_solution, atr, atr_solution, awesome_oscillator, bb_width,
    bb_width_solution, bollinger, bollinger_solution, cci, cci_solution, chaikin_oscillator,
    chaikin_oscillator_solution, choppiness, choppiness_solution, cmf, cmf_solution, cmo,
    cmo_solution, connors_rsi, connors_rsi_solution, coppock, coppock_solution, dema, dema_last,
    donchian, donchian_solution, dpo, dpo_solution, ease_of_movement, ease_of_movement_solution,
    elder_ray, elder_ray_solution, ema, ema_last, envelope, envelope_solution, force_index,
    force_index_solution, gmma, high_low_52, high_low_52_solution, hma, hma_last, ichimoku,
    ichimoku_solution, intraday_intensity, intraday_intensity_pct, intraday_intensity_pct_solution,
    intraday_intensity_solution, kama, kama_last, keltner, keltner_solution, kst, kst_solution,
    linear_regression, linear_regression_solution, ma_crossover, ma_crossover_solution, macd,
    macd_solution, mcginley, mcginley_last, mfi, mfi_solution, mom, mom_solution, natr, obv,
    obv_solution, pivot_points, pivot_points_solution, ppo, ppo_solution, rma, rma_last, rmi,
    rmi_solution, roc, rocp, rolling_correlation, rolling_correlation_solution, rsi, rsi_solution,
    rvol, rvol_solution, sar, sar_solution, sma, sma_last, stoch_rsi, stoch_rsi_solution,
    stochastics, stochastics_solution, supertrend, supertrend_solution, swing_index_series, tema,
    tema_last, true_range_series, tsi, tsi_solution, vwap, vwap_solution, willr, willr_solution,
    wma, wma_last, zigzag, zigzag_solution, AcceleratorBar, AcceleratorParams, AcceleratorSeries,
    AcceleratorSolution, AcceleratorState, AdParams, AdSeries, AdSolution, AdState, AdxBarOutput,
    AdxParams, AdxSeries, AdxSolution, AdxState, AlmaParams, AlmaState, ApoParams, ApoSeries,
    ApoSolution, ApoState, AsiBar, AsiParams, AsiSeries, AsiSolution, AsiState, AtrParams,
    AtrSeries, AtrSolution, AtrState, BbWidthParams, BbWidthSeries, BbWidthSolution, BbWidthState,
    BollingerBarOutput, BollingerParams, BollingerSeries, BollingerSolution, BollingerState,
    CciParams, CciSeries, CciSolution, CciState, ChaikinOscParams, ChaikinOscSeries,
    ChaikinOscSolution, ChaikinOscState, ChoppinessParams, ChoppinessSeries, ChoppinessSolution,
    ChoppinessState, CmfParams, CmfSeries, CmfSolution, CmfState, CmoParams, CmoSeries,
    CmoSolution, CmoState, ConnorsRsiParams, ConnorsRsiSeries, ConnorsRsiSolution, ConnorsRsiState,
    CoppockParams, CoppockSeries, CoppockSolution, CoppockState, DemaState, DonchianBarOutput,
    DonchianParams, DonchianSeries, DonchianSolution, DonchianState, DpoParams, DpoSeries,
    DpoSolution, DpoState, ElderRayBar, ElderRayParams, ElderRaySeries, ElderRaySolution,
    ElderRayState, EmaState, EnvelopeBar, EnvelopeMa, EnvelopeParams, EnvelopeSeries,
    EnvelopeSolution, EnvelopeState, EomParams, EomSeries, EomSolution, EomState, ForceIndexParams,
    ForceIndexSeries, ForceIndexSolution, ForceIndexState, GmmaBarOutput, GmmaParams, GmmaSeries,
    GmmaState, HighLow52Bar, HighLow52Params, HighLow52Series, HighLow52Solution, HighLow52State,
    HmaState, IchimokuBarOutput, IchimokuParams, IchimokuSeries, IchimokuSolution, IchimokuState,
    IntradayIntensityParams, IntradayIntensityPctSeries, IntradayIntensityPctSolution,
    IntradayIntensityPctState, IntradayIntensitySeries, IntradayIntensitySolution,
    IntradayIntensityState, KamaParams, KamaState, KeltnerBarOutput, KeltnerParams, KeltnerSeries,
    KeltnerSolution, KeltnerState, KstBar, KstParams, KstSeries, KstSolution, KstState, LinRegBar,
    LinRegParams, LinRegSolution, LinRegState, MaCross, MaCrossBar, MaCrossParams, MaCrossSeries,
    MaCrossSolution, MaCrossState, MaKind, MacdParams, MacdSeries, MacdSolution, MacdState,
    McGinleyParams, McGinleyState, MfiParams, MfiSeries, MfiSolution, MfiState, MomBarOutput,
    MomParams, MomSeries, MomSolution, MomState, NatrSeries, NatrState, ObvParams, ObvSeries,
    ObvSolution, ObvState, OscBar, PivotBar, PivotParams, PivotSeries, PivotSolution, PivotState,
    PivotType, PpoParams, PpoSeries, PpoSolution, PpoState, RmaState, RmiParams, RmiSeries,
    RmiSolution, RmiState, RocSeries, RocpSeries, RollingCorrParams, RollingCorrSeries,
    RollingCorrSolution, RollingCorrState, RsiParams, RsiSeries, RsiSolution, RsiState, RvolParams,
    RvolSeries, RvolSolution, RvolState, SarBarOutput, SarParams, SarSeries, SarSolution, SarState,
    SmaState, StdevKind, StochBarOutput, StochRsiBar, StochRsiParams, StochRsiSeries,
    StochRsiSolution, StochRsiState, StochState, StochasticParams, StochasticSeries,
    StochasticSolution, SupertrendBar, SupertrendParams, SupertrendSeries, SupertrendSolution,
    SupertrendState, TemaState, TsiBar, TsiParams, TsiSeries, TsiSolution, TsiState,
    ValidatedAccelerator, ValidatedAd, ValidatedAdx, ValidatedAlma, ValidatedApo, ValidatedAsi,
    ValidatedAtr, ValidatedBollinger, ValidatedCci, ValidatedChaikinOsc, ValidatedChoppiness,
    ValidatedCmf, ValidatedCmo, ValidatedConnorsRsi, ValidatedCoppock, ValidatedDonchian,
    ValidatedDpo, ValidatedElderRay, ValidatedEnvelope, ValidatedEom, ValidatedForceIndex,
    ValidatedGmma, ValidatedHighLow52, ValidatedIchimoku, ValidatedIntradayIntensity,
    ValidatedKama, ValidatedKeltner, ValidatedKst, ValidatedLinReg, ValidatedMaCross,
    ValidatedMacd, ValidatedMcGinley, ValidatedMfi, ValidatedMom, ValidatedObv, ValidatedPivot,
    ValidatedPpo, ValidatedRmi, ValidatedRollingCorr, ValidatedRsi, ValidatedRvol, ValidatedSar,
    ValidatedStochRsi, ValidatedStochastic, ValidatedSupertrend, ValidatedTsi, ValidatedVwap,
    ValidatedWillr, ValidatedZigZag, VwapMode, VwapParams, VwapPriceSource, VwapSeries,
    VwapSolution, VwapState, WillrParams, WillrSeries, WillrSolution, WillrState, WmaState,
    ZigZagBar, ZigZagParams, ZigZagPivot, ZigZagSeries, ZigZagSolution, ZigZagState,
};
