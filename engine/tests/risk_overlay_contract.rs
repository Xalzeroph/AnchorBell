use anchorbell_engine::m8::{FundingAction, FundingRateStatus};
use anchorbell_engine::risk::{evaluate_funding_overlay, FundingRiskState};

#[test]
fn missing_funding_metadata_halts_new_entries() {
    let decision =
        evaluate_funding_overlay(FundingAction::NoAction, FundingRateStatus::Missing, 0, 0);

    assert_eq!(decision.state, FundingRiskState::Halt);
    assert!(!decision.allow_base_strategy);
    assert!(!decision.reduce_only);
}

#[test]
fn adverse_carry_can_veto_new_risk_without_position() {
    let decision =
        evaluate_funding_overlay(FundingAction::Avoid, FundingRateStatus::Observed, -2, 0);

    assert_eq!(decision.state, FundingRiskState::Adverse);
    assert!(!decision.allow_base_strategy);
    assert!(!decision.reduce_only);
}

#[test]
fn exit_preserves_reduce_only_semantics_for_held_inventory() {
    let decision =
        evaluate_funding_overlay(FundingAction::Exit, FundingRateStatus::Observed, -4, 10);

    assert_eq!(decision.state, FundingRiskState::ReduceOnly);
    assert!(!decision.allow_base_strategy);
    assert!(decision.reduce_only);
}
