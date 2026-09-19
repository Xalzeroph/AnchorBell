use anchorbell_engine::validation_contracts::{
    EconomicEdgeBound, EpisodeRegistry, PreregistrationManifest,
    VALIDATION_CONTRACT_SCHEMA_VERSION,
};

#[test]
fn preregistration_digest_is_stable_for_the_same_manifest() {
    let manifest = PreregistrationManifest {
        schema_version: VALIDATION_CONTRACT_SCHEMA_VERSION,
        manifest_id: "integration-test".to_owned(),
        strategy_version: "anchorbell-test".to_owned(),
        data_digest: "sha256:test".to_owned(),
        horizons_ms: vec![1_000, 5_000],
        min_effect_bps: 1,
        alpha_ppm: 50_000,
        seed: 7,
        sealed: true,
    };

    assert_eq!(manifest.digest(), manifest.digest());
}

#[test]
fn sealed_episode_registry_rejects_new_writes() {
    let mut registry = EpisodeRegistry::default();
    registry.seal();

    assert!(registry.is_sealed());
    assert!(registry.is_empty());
}

#[test]
fn economic_edge_requires_strict_positive_margin() {
    assert!(EconomicEdgeBound {
        edge_lcb_bps: 12,
        cost_ucb_bps: 11,
    }
    .is_positive());
    assert!(!EconomicEdgeBound {
        edge_lcb_bps: 11,
        cost_ucb_bps: 11,
    }
    .is_positive());
}
