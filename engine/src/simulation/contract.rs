use serde::Serialize;

pub const SIMULATION_MANIFEST_SCHEMA_VERSION: u16 = 2;

/// Stable identity shared by replay, single-run simulation and batch runs.
/// The manifest is operational evidence with explicit policy lineage.
#[derive(Debug, Clone, Serialize)]
pub struct SimulationRunManifest {
    pub schema_version: u16,
    pub run_id: String,
    pub mode: String,
    pub policy_id: String,
    pub parent_policy_id: Option<String>,
    pub parameter_digest: String,
    pub data_digest: String,
    pub created_at_ms: u64,
    pub effective_from_ms: u64,
    pub effective_until_ms: Option<u64>,
    pub approval_state: String,
    pub rollback_target: Option<String>,
    pub build_identity: String,
    pub symbols: Vec<String>,
    pub policy_variants: Vec<String>,
}

impl SimulationRunManifest {
    pub fn compiled_build_identity() -> String {
        let configured = std::env::var("ANCHORBELL_BUILD_IDENTITY").ok();
        configured.unwrap_or_else(|| {
            format!(
                "pkg:{};git:{};tree:{};rustc:{}",
                env!("CARGO_PKG_VERSION"),
                option_env!("ANCHORBELL_GIT_SHA").unwrap_or("unknown"),
                option_env!("ANCHORBELL_GIT_DIRTY").unwrap_or("unknown"),
                option_env!("ANCHORBELL_RUSTC").unwrap_or("unknown"),
            )
        })
    }

    pub fn new(
        run_id: impl Into<String>,
        mode: impl Into<String>,
        policy_id: impl Into<String>,
        created_at_ms: u64,
        symbols: Vec<String>,
        policy_variants: Vec<String>,
    ) -> Self {
        Self {
            schema_version: SIMULATION_MANIFEST_SCHEMA_VERSION,
            run_id: run_id.into(),
            mode: mode.into(),
            policy_id: policy_id.into(),
            parent_policy_id: None,
            parameter_digest: "sha256:uncomputed".to_owned(),
            data_digest: "sha256:uncomputed".to_owned(),
            created_at_ms,
            effective_from_ms: created_at_ms,
            effective_until_ms: None,
            approval_state: "isolated".to_owned(),
            rollback_target: None,
            build_identity: Self::compiled_build_identity(),
            symbols,
            policy_variants,
        }
    }

    pub fn with_lineage(
        mut self,
        parent_policy_id: Option<String>,
        parameter_digest: impl Into<String>,
        data_digest: impl Into<String>,
        approval_state: impl Into<String>,
        rollback_target: Option<String>,
    ) -> Self {
        self.parent_policy_id = parent_policy_id;
        self.parameter_digest = parameter_digest.into();
        self.data_digest = data_digest.into();
        self.approval_state = approval_state.into();
        self.rollback_target = rollback_target;
        self
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let required = [
            self.run_id.as_str(),
            self.mode.as_str(),
            self.policy_id.as_str(),
            self.parameter_digest.as_str(),
            self.data_digest.as_str(),
            self.approval_state.as_str(),
            self.build_identity.as_str(),
        ];
        if self.schema_version != SIMULATION_MANIFEST_SCHEMA_VERSION
            || required.iter().any(|value| value.trim().is_empty())
            || !valid_digest(&self.parameter_digest)
            || !valid_digest(&self.data_digest)
            || self
                .parent_policy_id
                .as_ref()
                .is_some_and(|value| value.trim().is_empty())
            || self
                .rollback_target
                .as_ref()
                .is_some_and(|value| value.trim().is_empty())
            || self.effective_from_ms < self.created_at_ms
            || self
                .effective_until_ms
                .is_some_and(|until| until <= self.effective_from_ms)
            || self.symbols.is_empty()
            || self.policy_variants.is_empty()
        {
            return Err("simulation manifest contains invalid identity or time bounds");
        }
        let symbols = self
            .symbols
            .iter()
            .map(|value| value.trim().to_ascii_uppercase())
            .collect::<std::collections::BTreeSet<_>>();
        let variants = self
            .policy_variants
            .iter()
            .map(|value| value.trim())
            .collect::<std::collections::BTreeSet<_>>();
        if symbols.len() != self.symbols.len()
            || symbols.contains("")
            || variants.len() != self.policy_variants.len()
            || variants.contains("")
        {
            return Err("simulation manifest contains blank or duplicate collections");
        }
        Ok(())
    }
}

fn valid_digest(value: &str) -> bool {
    let Some(hex) = value.strip_prefix("sha256:") else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_identity_is_explicit_and_versioned() {
        let manifest = SimulationRunManifest::new(
            "run-001",
            "batch",
            "policy-v1",
            42,
            vec!["CXMTUSDT".to_owned()],
            vec!["baseline".to_owned()],
        )
        .with_lineage(
            Some("policy-v0".to_owned()),
            format!("sha256:{}", "0".repeat(64)),
            format!("sha256:{}", "1".repeat(64)),
            "isolated",
            Some("policy-v0".to_owned()),
        );
        assert_eq!(manifest.schema_version, SIMULATION_MANIFEST_SCHEMA_VERSION);
        assert_eq!(manifest.policy_id, "policy-v1");
        assert_eq!(manifest.parent_policy_id.as_deref(), Some("policy-v0"));
        assert_eq!(manifest.policy_variants, vec!["baseline"]);
        assert!(!SimulationRunManifest::compiled_build_identity().is_empty());
        assert!(!SimulationRunManifest::compiled_build_identity().contains("unknown-build"));
        assert!(manifest.validate().is_ok());
    }

    #[test]
    fn manifest_rejects_ambiguous_collections_and_time_bounds() {
        let mut manifest = SimulationRunManifest::new(
            "run-001",
            "batch",
            "policy-v1",
            42,
            vec!["CXMTUSDT".to_owned(), " cxmtusdt ".to_owned()],
            vec!["baseline".to_owned()],
        );
        manifest.effective_until_ms = Some(42);
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn manifest_rejects_uncomputed_evidence_digests() {
        let manifest = SimulationRunManifest::new(
            "run-001",
            "batch",
            "policy-v1",
            42,
            vec!["CXMTUSDT".to_owned()],
            vec!["baseline".to_owned()],
        );
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn manifest_rejects_malformed_sha256_digests() {
        let mut manifest = SimulationRunManifest::new(
            "run-001",
            "batch",
            "policy-v1",
            42,
            vec!["CXMTUSDT".to_owned()],
            vec!["baseline".to_owned()],
        );
        manifest.parameter_digest = "sha256:abc".into();
        manifest.data_digest = format!("sha256:{}", "0".repeat(64));
        assert!(manifest.validate().is_err());
    }
}
