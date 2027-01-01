//! Property tests: random paths, batch series ≡ incremental state.
//!
//! These complement fixed Excel-style fixtures: they catch branch/window bugs that no
//! hand-picked golden number hits. Run with the rest of `cargo test`.

#[cfg(test)]
mod tests {
    use crate::stocks::ta::*;
    use proptest::prelude::*;

    /// Finite closes in a trading-like magnitude band (avoids NaN/Inf by construction).
    fn closes_strategy() -> impl Strategy<Value = Vec<f64>> {
        prop::collection::vec(-500.0f64..500.0, 1..80)
    }

    fn hlc_strategy() -> impl Strategy<Value = (Vec<f64>, Vec<f64>, Vec<f64>)> {
        closes_strategy().prop_map(|close| {
            let high: Vec<_> = close.iter().map(|c| c + 0.5).collect();
            let low: Vec<_> = close.iter().map(|c| c - 0.5).collect();
            (high, low, close)
        })
    }

    fn approx_opt(a: Option<f64>, b: Option<f64>) -> Result<(), TestCaseError> {
        match (a, b) {
            (None, None) => Ok(()),
            (Some(x), Some(y)) => {
                prop_assert!((x - y).abs() < 1e-8, "{} vs {}", x, y);
                Ok(())
            }
            _ => {
                prop_assert!(false, "Option mismatch {:?} vs {:?}", a, b);
                Ok(())
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]

        #[test]
        fn sma_batch_matches_state(closes in closes_strategy(), period in 1usize..25) {
            let batch = sma(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = SmaState::new(period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.len(), streamed.len());
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
        }

        #[test]
        fn ema_batch_matches_state(closes in closes_strategy(), period in 1usize..25) {
            let batch = ema(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = EmaState::new(period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.len(), streamed.len());
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
        }

        #[test]
        fn stoch_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            k in 2usize..15,
            ks in 1usize..5,
            d in 1usize..5,
        ) {
            let p = StochasticParams::full(k, ks, d);
            let batch = stochastics(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = StochState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.k.len(), streamed.len());
            for i in 0..streamed.len() {
                approx_opt(batch.k[i], streamed[i].k)?;
                approx_opt(batch.d[i], streamed[i].d)?;
            }
        }

        #[test]
        fn rvol_batch_matches_state(
            volume in prop::collection::vec(0.0f64..10_000.0, 1..60),
            lookback in 1usize..20,
        ) {
            let p = RvolParams::new(lookback);
            let batch = rvol(&volume, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = RvolState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&volume).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.rvol.len(), streamed.len());
            for i in 0..streamed.len() {
                approx_opt(batch.rvol[i], streamed[i])?;
            }
        }

        #[test]
        fn vwap_cum_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            vol_scale in prop::collection::vec(0.1f64..5_000.0, 1..80),
        ) {
            let n = close.len();
            prop_assume!(!vol_scale.is_empty());
            let volume: Vec<f64> = (0..n).map(|i| vol_scale[i % vol_scale.len()]).collect();
            let p = VwapParams::cumulative_typical();
            let batch = vwap(&high, &low, &close, &volume, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = VwapState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close, &volume).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.vwap.len(), streamed.len());
            for i in 0..streamed.len() {
                approx_opt(batch.vwap[i], streamed[i])?;
            }
        }

        #[test]
        fn vwap_rolling_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            vol_scale in prop::collection::vec(0.1f64..5_000.0, 1..80),
            period in 2usize..15,
        ) {
            let n = close.len();
            prop_assume!(!vol_scale.is_empty());
            let volume: Vec<f64> = (0..n).map(|i| vol_scale[i % vol_scale.len()]).collect();
            let p = VwapParams::rolling_typical(period);
            let batch = vwap(&high, &low, &close, &volume, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = VwapState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close, &volume).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.vwap.len(), streamed.len());
            for i in 0..streamed.len() {
                approx_opt(batch.vwap[i], streamed[i])?;
            }
        }

        #[test]
        fn vwap_close_source_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            vol_scale in prop::collection::vec(0.1f64..5_000.0, 1..60),
        ) {
            let n = close.len();
            prop_assume!(!vol_scale.is_empty());
            let volume: Vec<f64> = (0..n).map(|i| vol_scale[i % vol_scale.len()]).collect();
            let p = VwapParams {
                mode: VwapMode::Cumulative,
                price_source: VwapPriceSource::Close,
            };
            let batch = vwap(&high, &low, &close, &volume, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = VwapState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close, &volume).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(batch.vwap[i], streamed[i])?;
            }
        }

        #[test]
        fn bollinger_full_series_matches_state(
            closes in prop::collection::vec(-200.0f64..200.0, 5..80),
            period in 2usize..20,
            num_std in 0.5f64..3.0,
        ) {
            let p = BollingerParams::new(period, num_std);
            let batch = bollinger(&closes, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = BollingerState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.middle.len(), streamed.len());
            for i in 0..streamed.len() {
                match (streamed[i], batch.middle[i], batch.upper[i], batch.lower[i]) {
                    (None, None, None, None) => {}
                    (Some(bar), Some(m), Some(u), Some(l)) => {
                        prop_assert!((bar.middle - m).abs() < 1e-8);
                        prop_assert!((bar.upper - u).abs() < 1e-8);
                        prop_assert!((bar.lower - l).abs() < 1e-8);
                    }
                    other => prop_assert!(false, "bollinger bar mismatch at {i}: {other:?}"),
                }
            }
        }

        #[test]
        fn bollinger_population_full_series(
            closes in prop::collection::vec(-100.0f64..100.0, 10..60),
            period in 2usize..15,
        ) {
            let p = BollingerParams::with_stdev(period, 2.0, StdevKind::Population);
            let batch = bollinger(&closes, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = BollingerState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..streamed.len() {
                match (streamed[i].map(|b| b.middle), batch.middle[i]) {
                    (None, None) => {}
                    (Some(a), Some(b)) => prop_assert!((a - b).abs() < 1e-8),
                    other => prop_assert!(false, "{other:?}"),
                }
            }
        }

        #[test]
        fn macd_full_series_matches_state(
            closes in prop::collection::vec(-100.0f64..100.0, 40..90),
        ) {
            let p = MacdParams::standard();
            let batch = macd(&closes, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = MacdState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.macd.len(), streamed.len());
            for i in 0..streamed.len() {
                match (streamed[i], batch.macd[i], batch.signal[i], batch.histogram[i]) {
                    (None, None, None, None) => {}
                    // State returns None until signal ready; batch may have macd before signal.
                    (None, Some(_), None, None) => {}
                    (Some((m, s, h)), Some(bm), Some(bs), Some(bh)) => {
                        prop_assert!((m - bm).abs() < 1e-7);
                        prop_assert!((s - bs).abs() < 1e-7);
                        prop_assert!((h - bh).abs() < 1e-7);
                    }
                    other => prop_assert!(false, "macd mismatch at {i}: {other:?}"),
                }
            }
        }

        #[test]
        fn keltner_full_series_matches_state(
            (high, low, close) in hlc_strategy(),
        ) {
            prop_assume!(close.len() >= 30);
            let p = KeltnerParams::standard();
            let batch = keltner(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = KeltnerState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..streamed.len() {
                match (streamed[i], batch.middle[i], batch.upper[i], batch.atr[i]) {
                    (None, None, None, None) => {}
                    // ATR may warm before EMA or vice versa → batch None on channel, state None.
                    (None, _, _, _) => {}
                    (Some(bar), Some(m), Some(u), Some(a)) => {
                        prop_assert!((bar.middle - m).abs() < 1e-8);
                        prop_assert!((bar.upper - u).abs() < 1e-8);
                        prop_assert!((bar.atr - a).abs() < 1e-8);
                    }
                    other => prop_assert!(false, "keltner mismatch at {i}: {other:?}"),
                }
            }
        }

        #[test]
        fn rsi_batch_matches_state(closes in closes_strategy(), period in 2usize..20) {
            let p = RsiParams::new(period);
            let batch = rsi(&closes, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = RsiState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st
                .push_bars(&closes)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.rsi.len(), streamed.len());
            for i in 0..streamed.len() {
                approx_opt(batch.rsi[i], streamed[i])?;
            }
        }

        #[test]
        fn atr_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            period in 2usize..20,
        ) {
            let p = AtrParams::new(period);
            let batch = atr(&high, &low, &close, p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = AtrState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st
                .push_bars(&high, &low, &close)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(batch.atr.len(), streamed.len());
            for i in 0..streamed.len() {
                approx_opt(batch.atr[i], streamed[i])?;
            }
        }

        #[test]
        fn sma_last_matches_series_tail(
            closes in prop::collection::vec(-200.0f64..200.0, 5..50),
            period in 1usize..20,
        ) {
            let series = sma(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let last = sma_last(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let tail = series.iter().rev().find_map(|x| *x);
            approx_opt(last, tail)?;
        }

        #[test]
        fn ema_last_matches_series_tail(
            closes in prop::collection::vec(-200.0f64..200.0, 5..50),
            period in 1usize..20,
        ) {
            let series = ema(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let last = ema_last(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let tail = series.iter().rev().find_map(|x| *x);
            approx_opt(last, tail)?;
        }

        #[test]
        fn wma_batch_matches_state(closes in closes_strategy(), period in 1usize..20) {
            let batch = wma(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = WmaState::new(period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
        }

        #[test]
        fn hma_batch_matches_state(
            closes in prop::collection::vec(-200.0f64..200.0, 10..60),
            period in 2usize..25,
        ) {
            let batch = hma(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = HmaState::new(period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
        }

        #[test]
        fn linreg_batch_matches_state(
            series in prop::collection::vec(-200.0f64..200.0, 5..50),
            period in 2usize..20,
        ) {
            let p = LinRegParams::new(period);
            let batch = linear_regression(&series, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = LinRegState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&series).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.len() {
                match (batch[i], streamed[i]) {
                    (None, None) => {}
                    (Some(a), Some(b)) => {
                        prop_assert!((a.slope - b.slope).abs() < 1e-9);
                        prop_assert!((a.r_squared - b.r_squared).abs() < 1e-9);
                    }
                    other => prop_assert!(false, "{other:?}"),
                }
            }
        }

        #[test]
        fn donchian_batch_matches_state(
            (high, low, _close) in hlc_strategy(),
            period in 2usize..20,
        ) {
            let p = DonchianParams::new(period);
            let batch = donchian(&high, &low, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = DonchianState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.upper.len() {
                match (streamed[i], batch.upper[i], batch.lower[i]) {
                    (None, None, None) => {}
                    (Some(bar), Some(u), Some(l)) => {
                        prop_assert!((bar.upper - u).abs() < 1e-12);
                        prop_assert!((bar.lower - l).abs() < 1e-12);
                    }
                    other => prop_assert!(false, "{other:?}"),
                }
            }
        }

        #[test]
        fn willr_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            period in 2usize..20,
        ) {
            let p = WillrParams::new(period);
            let batch = willr(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = WillrState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.willr.len() {
                approx_opt(batch.willr[i], streamed[i])?;
            }
        }

        #[test]
        fn obv_batch_matches_state(
            (closes, volume) in closes_strategy().prop_flat_map(|closes| {
                let n = closes.len();
                prop::collection::vec(0.0f64..1e6, n..=n)
                    .prop_map(move |volume| (closes.clone(), volume))
            }),
        ) {
            let p = ObvParams::default_pack();
            let batch = obv(&closes, &volume, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = ObvState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes, &volume).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.obv.len() {
                approx_opt(batch.obv[i], streamed[i])?;
            }
        }

        #[test]
        fn cci_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            period in 2usize..20,
        ) {
            let p = CciParams::new(period);
            let batch = cci(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = CciState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.cci.len() {
                approx_opt(batch.cci[i], streamed[i])?;
            }
        }

        #[test]
        fn adx_batch_matches_state((high, low, close) in hlc_strategy()) {
            prop_assume!(close.len() >= 40);
            let p = AdxParams::period_14();
            let batch = adx(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = AdxState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..streamed.len() {
                approx_opt(batch.plus_di[i], streamed[i].plus_di)?;
                approx_opt(batch.minus_di[i], streamed[i].minus_di)?;
                approx_opt(batch.dx[i], streamed[i].dx)?;
                approx_opt(batch.adx[i], streamed[i].adx)?;
            }
        }

        #[test]
        fn mom_batch_matches_state(
            closes in prop::collection::vec(-200.0f64..200.0, 5..50),
            period in 1usize..15,
        ) {
            let p = MomParams::new(period);
            let batch = mom(&closes, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = MomState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.mom.len() {
                approx_opt(batch.mom[i], streamed[i].and_then(|b| b.mom))?;
            }
        }

        #[test]
        fn mfi_batch_matches_state(
            (high, low, close, volume) in hlc_strategy().prop_flat_map(|(high, low, close)| {
                let n = close.len();
                prop::collection::vec(1.0f64..1e5, n..=n).prop_map(move |volume| {
                    (high.clone(), low.clone(), close.clone(), volume)
                })
            }),
        ) {
            prop_assume!(close.len() >= 20);
            let p = MfiParams::period_14();
            let batch = mfi(&high, &low, &close, &volume, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = MfiState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close, &volume).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.mfi.len() {
                approx_opt(batch.mfi[i], streamed[i])?;
            }
        }

        #[test]
        fn supertrend_batch_matches_state((high, low, close) in hlc_strategy()) {
            prop_assume!(close.len() >= 25);
            let p = SupertrendParams::standard();
            let batch = supertrend(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = SupertrendState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..streamed.len() {
                match (streamed[i], batch.value[i], batch.direction[i]) {
                    (None, None, None) => {}
                    (Some(bar), Some(v), Some(d)) => {
                        prop_assert!((bar.value - v).abs() < 1e-8);
                        prop_assert_eq!(bar.direction, d);
                    }
                    other => prop_assert!(false, "{other:?}"),
                }
            }
        }

        #[test]
        fn sar_batch_matches_state((high, low, close) in hlc_strategy()) {
            prop_assume!(close.len() >= 5);
            let p = SarParams::standard();
            let batch = sar(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = SarState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..streamed.len() {
                match (streamed[i], batch.sar[i], batch.direction[i]) {
                    (None, None, None) => {}
                    (Some(bar), Some(v), Some(d)) => {
                        prop_assert!((bar.sar - v).abs() < 1e-8);
                        prop_assert_eq!(bar.direction, d);
                    }
                    other => prop_assert!(false, "{other:?}"),
                }
            }
        }

        #[test]
        fn natr_batch_matches_state((high, low, close) in hlc_strategy()) {
            prop_assume!(close.len() >= 20);
            let p = AtrParams::period_14();
            let batch = natr(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = NatrState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&high, &low, &close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.natr.len() {
                approx_opt(batch.natr[i], streamed[i])?;
            }
        }

        #[test]
        fn dema_tema_rma_kama_batch_matches_state(
            closes in prop::collection::vec(-200.0f64..200.0, 15..50),
            period in 2usize..12,
        ) {
            let batch = dema(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = DemaState::new(period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
            let batch = tema(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = TemaState::new(period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
            let batch = rma(&closes, period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = RmaState::new(period).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
            let p = KamaParams::new(period, 2, 30.max(period + 1));
            let batch = kama(&closes, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = KamaState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..batch.len() {
                approx_opt(batch[i], streamed[i])?;
            }
        }

        #[test]
        fn ichimoku_batch_matches_state((high, low, close) in hlc_strategy()) {
            prop_assume!(close.len() >= 12);
            let p = IchimokuParams::new(3, 5, 8, 3);
            let batch = ichimoku(&high, &low, &close, p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut st = IchimokuState::new(p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let streamed = st
                .push_bars(&high, &low, &close)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..close.len() {
                approx_opt(batch.tenkan[i], streamed[i].tenkan)?;
                approx_opt(batch.kijun[i], streamed[i].kijun)?;
                approx_opt(batch.span_a[i], streamed[i].span_a)?;
                approx_opt(batch.span_b[i], streamed[i].span_b)?;
                approx_opt(batch.chikou[i], Some(streamed[i].chikou))?;
            }
        }

        #[test]
        fn ad_cmf_chaikin_force_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            vol_scale in prop::collection::vec(0.1f64..5_000.0, 1..80),
        ) {
            let n = close.len();
            let volume: Vec<f64> = (0..n).map(|i| vol_scale[i % vol_scale.len()]).collect();

            let ad_batch = ad(&high, &low, &close, &volume, AdParams::default_pack())
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut ad_st = AdState::new(AdParams::default_pack())
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let ad_stream = ad_st
                .push_bars(&high, &low, &close, &volume)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(ad_batch.ad[i], Some(ad_stream[i]))?;
            }

            let cmf_p = CmfParams::new(5);
            let cmf_batch = cmf(&high, &low, &close, &volume, cmf_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut cmf_st = CmfState::new(cmf_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let cmf_stream = cmf_st
                .push_bars(&high, &low, &close, &volume)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(cmf_batch.cmf[i], cmf_stream[i])?;
            }

            prop_assume!(n >= 12);
            let ck_p = ChaikinOscParams::standard();
            let ck_batch = chaikin_oscillator(&high, &low, &close, &volume, ck_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut ck_st = ChaikinOscState::new(ck_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let ck_stream = ck_st
                .push_bars(&high, &low, &close, &volume)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(ck_batch.osc[i], ck_stream[i])?;
            }

            let fi_p = ForceIndexParams::new(3);
            let fi_batch = force_index(&close, &volume, fi_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut fi_st = ForceIndexState::new(fi_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let fi_stream = fi_st
                .push_bars(&close, &volume)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(fi_batch.force[i], fi_stream[i])?;
            }
        }

        #[test]
        fn wave2_oscillators_batch_matches_state(closes in closes_strategy()) {
            prop_assume!(closes.len() >= 40);

            let sr_p = StochRsiParams::new(5, 5, 3, 3);
            let sr_batch = stoch_rsi(&closes, sr_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut sr_st = StochRsiState::new(sr_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let sr_stream = sr_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(sr_batch.k[i], sr_stream[i].k)?;
                approx_opt(sr_batch.d[i], sr_stream[i].d)?;
            }

            let tsi_p = TsiParams::new(8, 4, 4);
            let tsi_batch = tsi(&closes, tsi_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut tsi_st = TsiState::new(tsi_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let tsi_stream = tsi_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(tsi_batch.tsi[i], tsi_stream[i].tsi)?;
                approx_opt(tsi_batch.signal[i], tsi_stream[i].signal)?;
            }

            let cmo_p = CmoParams::new(7);
            let cmo_batch = cmo(&closes, cmo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut cmo_st = CmoState::new(cmo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let cmo_stream = cmo_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(cmo_batch.cmo[i], cmo_stream[i])?;
            }

            let ppo_p = PpoParams::new(5, 12, 4);
            let ppo_batch = ppo(&closes, ppo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut ppo_st = PpoState::new(ppo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let ppo_stream = ppo_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(ppo_batch.ppo[i], ppo_stream[i].line)?;
            }
            let apo_batch = apo(&closes, ppo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut apo_st = ApoState::new(ppo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let apo_stream = apo_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(apo_batch.apo[i], apo_stream[i].line)?;
            }

            let rmi_p = RmiParams::new(8, 3);
            let rmi_batch = rmi(&closes, rmi_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut rmi_st = RmiState::new(rmi_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let rmi_stream = rmi_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(rmi_batch.rmi[i], rmi_stream[i])?;
            }

            let cr_p = ConnorsRsiParams::new(3, 2, 8);
            let cr_batch = connors_rsi(&closes, cr_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut cr_st = ConnorsRsiState::new(cr_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let cr_stream = cr_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(cr_batch.crsi[i], cr_stream[i])?;
            }
        }

        #[test]
        fn wave3_averages_batch_matches_state(closes in closes_strategy()) {
            prop_assume!(closes.len() >= 25);

            let alma_p = AlmaParams::standard();
            let alma_batch = alma(&closes, alma_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut alma_st = AlmaState::new(alma_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let alma_stream = alma_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(alma_batch[i], alma_stream[i])?;
            }

            let md_p = McGinleyParams::period_14();
            let md_batch = mcginley(&closes, md_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut md_st = McGinleyState::new(md_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let md_stream = md_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(md_batch[i], md_stream[i])?;
            }

            let env_p = EnvelopeParams::new(10, 2.0, EnvelopeMa::Ema);
            let env_batch = envelope(&closes, env_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut env_st = EnvelopeState::new(env_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let env_stream = env_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(env_batch.middle[i], env_stream[i].map(|b| b.middle))?;
            }

            let bb_p = BollingerParams::new(10, 2.0);
            let bbw_batch = bb_width(&closes, bb_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut bbw_st = BbWidthState::new(bb_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let bbw_stream = bbw_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(bbw_batch.width[i], bbw_stream[i])?;
            }

            let mx_p = MaCrossParams::ema(4, 9);
            let mx_batch = ma_crossover(&closes, mx_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut mx_st = MaCrossState::new(mx_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mx_stream = mx_st.push_bars(&closes).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..closes.len() {
                approx_opt(mx_batch.spread[i], mx_stream[i].spread)?;
            }
        }

        #[test]
        fn wave4_cycle_trend_batch_matches_state(
            (high, low, close) in hlc_strategy(),
        ) {
            prop_assume!(close.len() >= 40);

            let cp_p = CoppockParams::new(5, 8, 6);
            let cp_batch = coppock(&close, cp_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut cp_st = CoppockState::new(cp_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let cp_stream = cp_st.push_bars(&close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..close.len() {
                approx_opt(cp_batch.coppock[i], cp_stream[i])?;
            }

            let dpo_p = DpoParams::new(8);
            let dpo_batch = dpo(&close, dpo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut dpo_st = DpoState::new(dpo_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let dpo_stream = dpo_st.push_bars(&close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..close.len() {
                approx_opt(dpo_batch.dpo[i], dpo_stream[i])?;
            }

            let er_p = ElderRayParams::new(6);
            let er_batch = elder_ray(&high, &low, &close, er_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut er_st = ElderRayState::new(er_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let er_stream = er_st
                .push_bars(&high, &low, &close)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..close.len() {
                approx_opt(er_batch.bull[i], er_stream[i].map(|b| b.bull))?;
                approx_opt(er_batch.bear[i], er_stream[i].map(|b| b.bear))?;
            }

            let kst_p = KstParams::new(4, 5, 6, 8, 3, 3, 3, 4, 3);
            let kst_batch = kst(&close, kst_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut kst_st = KstState::new(kst_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let kst_stream = kst_st.push_bars(&close).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..close.len() {
                approx_opt(kst_batch.kst[i], kst_stream[i].kst)?;
            }

            let ch_p = ChoppinessParams::new(8);
            let ch_batch = choppiness(&high, &low, &close, ch_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut ch_st = ChoppinessState::new(ch_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let ch_stream = ch_st
                .push_bars(&high, &low, &close)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..close.len() {
                approx_opt(ch_batch.chop[i], ch_stream[i])?;
            }

            let zh: Vec<f64> = close.iter().map(|c| c.abs() + 1.0).collect();
            let zl: Vec<f64> = close.iter().map(|c| c.abs() + 0.5).collect();
            let zz_p = ZigZagParams::new(4.0);
            let zz_batch = zigzag(&zh, &zl, zz_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut zz_st = ZigZagState::new(zz_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let _ = zz_st.push_bars(&zh, &zl).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let zz_stream = zz_st.series();
            prop_assert_eq!(zz_batch.pivots, zz_stream.pivots);
            prop_assert_eq!(zz_batch.confirmed, zz_stream.confirmed);
        }

        #[test]
        fn wave5_remaining_batch_matches_state(
            (high, low, close) in hlc_strategy(),
            vol_scale in prop::collection::vec(0.1f64..5_000.0, 1..80),
        ) {
            prop_assume!(close.len() >= 40);
            let n = close.len();
            let volume: Vec<f64> = (0..n).map(|i| vol_scale[i % vol_scale.len()]).collect();
            let open = close.clone();

            let ac_p = AcceleratorParams::new(3, 8, 3);
            let ac_batch = accelerator(&high, &low, ac_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut ac_st = AcceleratorState::new(ac_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                let _ = ac_st.push(high[i], low[i]).map_err(|e| TestCaseError::fail(format!("{e}")))?;
                approx_opt(ac_batch.ao[i], ac_st.last_ao())?;
                approx_opt(ac_batch.ac[i], ac_st.last().map(|b| b.ac))?;
            }

            let asi_p = AsiParams::limit_3();
            let asi_batch = asi(&open, &high, &low, &close, asi_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut asi_st = AsiState::new(asi_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let asi_stream = asi_st
                .push_bars(&open, &high, &low, &close)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(asi_batch.si[i], asi_stream[i].si)?;
                approx_opt(asi_batch.asi[i], Some(asi_stream[i].asi))?;
            }

            let iii_p = IntradayIntensityParams::new(8);
            let iii_batch = intraday_intensity(&high, &low, &close, &volume, iii_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut iii_st = IntradayIntensityState::new(iii_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let iii_stream = iii_st
                .push_bars(&high, &low, &close, &volume)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let pct_batch = intraday_intensity_pct(&high, &low, &close, &volume, iii_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut pct_st = IntradayIntensityPctState::new(iii_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let pct_stream = pct_st
                .push_bars(&high, &low, &close, &volume)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(iii_batch.iii[i], iii_stream[i])?;
                approx_opt(pct_batch.ii_pct[i], pct_stream[i])?;
            }

            let eom_p = EomParams::new(5, 1e6);
            let eom_batch = ease_of_movement(&high, &low, &volume, eom_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut eom_st = EomState::new(eom_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let eom_stream = eom_st
                .push_bars(&high, &low, &volume)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(eom_batch.eom[i], eom_stream[i])?;
            }

            let piv_p = PivotParams::traditional();
            let piv_batch = pivot_points(&open, &high, &low, &close, piv_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut piv_st = PivotState::new(piv_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let piv_stream = piv_st
                .push_bars(&open, &high, &low, &close)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            prop_assert_eq!(piv_batch.bars, piv_stream);

            let hl_p = HighLow52Params::new(12);
            let hl_batch = high_low_52(&high, &low, hl_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut hl_st = HighLow52State::new(hl_p).map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let hl_stream = hl_st
                .push_bars(&high, &low)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(hl_batch.high[i], hl_stream[i].map(|b| b.high))?;
                approx_opt(hl_batch.low[i], hl_stream[i].map(|b| b.low))?;
            }

            let corr_p = RollingCorrParams::new(8);
            let corr_batch = rolling_correlation(&close, &high, corr_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let mut corr_st = RollingCorrState::new(corr_p)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            let corr_stream = corr_st
                .push_bars(&close, &high)
                .map_err(|e| TestCaseError::fail(format!("{e}")))?;
            for i in 0..n {
                approx_opt(corr_batch.corr[i], corr_stream[i])?;
            }
        }
    }
}
