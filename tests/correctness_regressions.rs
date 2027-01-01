//! Regressions for the 0.6.0 formula / domain fixes.

use finance_solution::*;

#[test]
fn rate_zero_periods_nonzero_values_is_unsolvable() {
    let err = rate(0, 1_000.0, 0.0, false).unwrap_err();
    assert!(matches!(err, FinanceError::Unsolvable { .. }));
}

#[test]
fn rate_fv_zero_with_periods_is_minus_one() {
    let r = rate(5, 1_000.0, 0.0, false).unwrap();
    assert!((r + 1.0).abs() < 1e-15);
}

#[test]
fn continuous_apr_ear_negative_matches_exp() {
    let apr = -0.05;
    let sol = apr_continuous(apr).unwrap();
    let expected = apr.exp() - 1.0;
    assert!((sol.ear() - expected).abs() < 1e-14);
    let back = ear_continuous(expected).unwrap();
    assert!((back.apr() - apr).abs() < 1e-12);
}

#[test]
fn convert_apr_to_ear_rejects_negative_base() {
    // 1 + apr/n < 0 → not real
    assert!(convert_apr_to_ear(-3.0, 1).is_err());
}

#[test]
fn annuity_due_accumulator_matches_closed_form() {
    let (rate, n, pmt) = (0.034, 10, 500.0);
    let closed = present_value_annuity(rate, n, pmt, true).unwrap();
    let acc = present_value_annuity_accumulator(rate, n, pmt, true).unwrap();
    assert!((closed - acc).abs() < 1e-9, "closed={closed} acc={acc}");
}

#[test]
fn npv_schedule_uses_product_of_forwards() {
    let rates = [0.034, 0.089, 0.055];
    let cfs = [-1000.0, 200.0, 300.0, 500.0];
    let npv = net_present_value_schedule(&rates, &cfs).unwrap();
    let mut df = 1.0;
    let mut expected = cfs[0];
    for i in 0..rates.len() {
        df /= 1.0 + rates[i];
        expected += cfs[i + 1] * df;
    }
    assert!((npv - expected).abs() < 1e-12);
}

#[test]
fn american_put_sigma_zero_not_below_intrinsic() {
    let p = CrrParams::new(
        90.0,
        100.0,
        1.0,
        0.05,
        0.0,
        0.0,
        40,
        ExerciseStyle::American,
    );
    let px = crr_price(p, OptionType::Put).unwrap();
    assert!(px + 1e-12 >= 10.0, "got {px}");
}

#[test]
fn black76_theta_atm_positive_rate_less_negative_than_old_sign() {
    // Calendar theta with F fixed: −diffusion + rV. The old formula −diffusion − rV
    // is more negative by 2 r V. Check the analytic identity vs a tiny T bump.
    let p = Black76Params::atm_one_year(100.0, 0.05, 0.20);
    let g = black76_greeks(p, OptionType::Call).unwrap();
    let mut p_up = p;
    p_up.time_years = p.time_years + 1e-5;
    let mut p_dn = p;
    p_dn.time_years = p.time_years - 1e-5;
    let v_up = black76_price(p_up, OptionType::Call).unwrap();
    let v_dn = black76_price(p_dn, OptionType::Call).unwrap();
    // dV/dT ≈ (v_up - v_dn) / 2h ; calendar dV/dt = −dV/dT
    let d_v_d_t = (v_up - v_dn) / (2.0 * 1e-5);
    let calendar = -d_v_d_t;
    assert!(
        (g.theta - calendar).abs() < 0.05,
        "theta={} fd_calendar={}",
        g.theta,
        calendar
    );
}

#[test]
fn gmma_standard_longest_warmup() {
    let closes: Vec<f64> = (1..=70).map(|x| 100.0 + x as f64).collect();
    let s = gmma(&closes, GmmaParams::standard()).unwrap();
    assert!(s.long[5][58].is_none());
    assert!(s.long[5][59].is_some());
    assert!(s.short[0][2].is_some());
}

#[test]
fn close_outside_bar_rejected() {
    let h = [10.0, 11.0];
    let l = [9.0, 10.0];
    let c = [10.5, 12.0]; // bar 1 close > high
    assert!(atr(&h, &l, &c, AtrParams::period_14()).is_err());
}
