use finance_solution::*;

fn negative_rate_solution(continuous: bool) -> TvmSolution {
    future_value_solution(-0.5, 4, -1000.0, continuous).unwrap()
}

#[test]
fn checked_scenarios_return_invalid_rescaled_rates() {
    for continuous in [false, true] {
        let s = negative_rate_solution(continuous);
        let expected = FinanceError::InvalidRate { rate: -2.0 };
        assert_eq!(
            s.present_value_vary_compounding_periods_checked(&[4, 1], false)
                .unwrap_err(),
            expected
        );
        assert_eq!(
            s.present_value_vary_compounding_periods_checked(&[], true)
                .unwrap_err(),
            expected
        );
        assert_eq!(
            s.future_value_vary_compounding_periods_checked(&[4, 1], false)
                .unwrap_err(),
            expected
        );
        assert_eq!(
            s.future_value_vary_compounding_periods_checked(&[], true)
                .unwrap_err(),
            expected
        );
    }
}

#[test]
fn checked_scenarios_report_the_first_error_in_input_order() {
    let s = negative_rate_solution(false);
    let zero_first = s
        .present_value_vary_compounding_periods_checked(&[4, 0, 1], true)
        .unwrap_err();
    assert!(matches!(
        zero_first,
        FinanceError::NonFinite { field: "rate", value } if value == f64::NEG_INFINITY
    ));
    assert_eq!(
        s.present_value_vary_compounding_periods_checked(&[1, 0], true)
            .unwrap_err(),
        FinanceError::InvalidRate { rate: -2.0 }
    );

    let zero_rate = future_value_solution(0.0, 0, -1000.0, false).unwrap();
    let nan = [
        zero_rate.present_value_vary_compounding_periods_checked(&[0], false),
        zero_rate.future_value_vary_compounding_periods_checked(&[0], false),
    ];
    for result in nan {
        assert!(matches!(
            result,
            Err(FinanceError::NonFinite { field: "rate", value }) if value.is_nan()
        ));
    }
}

#[test]
fn checked_discount_scenarios_reject_zero_future_values() {
    for amount in [0.0, -0.0] {
        let s = future_value_solution(0.0, 1, amount, false).unwrap();
        for (periods, continuous) in [(&[1][..], false), (&[][..], true)] {
            assert_eq!(
                s.present_value_vary_compounding_periods_checked(periods, continuous)
                    .unwrap_err(),
                FinanceError::ZeroValue {
                    field: "future_value"
                }
            );
        }
        assert!(s
            .present_value_vary_compounding_periods_checked(&[], false)
            .unwrap()
            .entries
            .is_empty());
    }

    // Subnormal future values are tiny nonzero amounts, not ZeroValue.
    let s = future_value_solution(0.0, 1, 1e-320, false).unwrap();
    let scenarios = s
        .present_value_vary_compounding_periods_checked(&[1], false)
        .unwrap();
    assert_eq!(scenarios.entries.len(), 1);
    assert!(scenarios.entries[0].output.is_finite());
}

#[test]
fn checked_scenarios_return_non_finite_calculation_results() {
    // Consolidating two losses of 50% into one period gives a rate of -100%.
    // The nonzero future value cannot be recovered by dividing by zero growth.
    let s = future_value_solution(-0.5, 2, -1000.0, false).unwrap();
    assert_eq!(s.future_value(), 250.0);
    let err = s
        .present_value_vary_compounding_periods_checked(&[2, 1], false)
        .unwrap_err();
    // Discounting at -100% reports either a non-finite result or an invalid rate.
    assert!(
        matches!(
            err,
            FinanceError::NonFinite {
                field: "present_value",
                ..
            }
        ) || err == FinanceError::InvalidRate { rate: -1.0 }
    );

    let high = future_value_solution(100.0, 10, -1000.0, false).unwrap();
    assert!(high
        .future_value_vary_compounding_periods_checked(&[10], false)
        .is_ok());
    assert!(matches!(
        high.future_value_vary_compounding_periods_checked(&[10], true),
        Err(FinanceError::NonFinite {
            field: "future_value",
            value
        }) if value == f64::INFINITY
    ));
}

fn assert_same(new: &ScenarioList, old: &ScenarioList) {
    assert_eq!(new.setup, old.setup);
    assert_eq!(new.input_variable, old.input_variable);
    assert_eq!(new.output_variable, old.output_variable);
    assert_eq!(new.entries.len(), old.entries.len());
    for (a, b) in new.entries.iter().zip(&old.entries) {
        assert_eq!(a.input.to_bits(), b.input.to_bits());
        assert_eq!(a.output.to_bits(), b.output.to_bits());
    }
}

#[test]
fn checked_scenarios_match_existing_methods_on_success() {
    for continuous in [false, true] {
        for rate in [-0.2, 0.0, 0.05, 2.0] {
            for amount in [-1000.0, 1000.0] {
                let s = future_value_solution(rate, 2, amount, continuous).unwrap();
                for periods in [&[][..], &[1][..], &[12, 2, 2, 1][..], &[u32::MAX][..]] {
                    for include_continuous in [false, true] {
                        let pv = s
                            .present_value_vary_compounding_periods_checked(
                                periods,
                                include_continuous,
                            )
                            .unwrap();
                        let fv = s
                            .future_value_vary_compounding_periods_checked(
                                periods,
                                include_continuous,
                            )
                            .unwrap();
                        assert_same(
                            &pv,
                            &s.present_value_vary_compounding_periods(periods, include_continuous),
                        );
                        assert_same(
                            &fv,
                            &s.future_value_vary_compounding_periods(periods, include_continuous),
                        );
                        assert_eq!(
                            pv.entries.len(),
                            periods.len() + usize::from(include_continuous)
                        );
                        for (i, &n) in periods.iter().enumerate() {
                            let scaled = (rate * 2.0) / f64::from(n);
                            assert_eq!(pv.entries[i].input, f64::from(n));
                            // n-period rows are always discrete; continuous is a separate entry.
                            assert_eq!(
                                pv.entries[i].output.to_bits(),
                                present_value(scaled, n, s.future_value(), false)
                                    .unwrap()
                                    .to_bits()
                            );
                            assert_eq!(
                                fv.entries[i].output.to_bits(),
                                future_value(scaled, n, s.present_value(), false)
                                    .unwrap()
                                    .to_bits()
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
#[should_panic(expected = "validated TvmSolution inputs")]
fn existing_discount_scenarios_keep_their_panic_message() {
    negative_rate_solution(false).present_value_vary_compounding_periods(&[0], false);
}
