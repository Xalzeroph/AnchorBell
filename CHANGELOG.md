# Changelog

## Unreleased

## v0.2.0 — 2026-12-09

- Streamlined the Cargo build and GitHub delivery workflows.
- Removed obsolete one-off source transformation and build-gate scripts.
- Added portable Windows runtime packaging and a source-independent dashboard launcher.
- Kept trading risk and production authorization boundaries unchanged.

- Connected queue-ahead, trade-through, and entry-latency assumptions to JSONL replay.
- Added model assumptions to simulation metrics so every run reports its fill model.
- Added versioned atomic session checkpoints with fail-closed validation.
- Added dashboard health, liveness, and metrics-backed readiness probes.
- Added typed latency, markout, model-evidence, and data-quality contracts.
- Preserved maker-only, closed-equity-session, fail-closed, and production-disabled
  boundaries.

This project does not claim Testnet or Production execution evidence until the
corresponding runbook scenarios are completed with separately retained evidence.
