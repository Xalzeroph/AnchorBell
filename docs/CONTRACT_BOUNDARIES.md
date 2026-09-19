# AnchorBell contract boundaries

AnchorBell is organized around contracts that keep market evidence, strategy
mathematics, risk decisions, execution, and evaluation separate.

## Evidence plane

The evidence plane owns timestamps, external close anchors, Binance market
events, funding metadata, and replay provenance. It must preserve the
difference between when a fact was valid and when it was received.

## Strategy plane

The strategy plane transforms admitted evidence into a directional opportunity.
It may calculate basis, expected edge, uncertainty, and maker quote intent. It
does not submit orders or read exchange state directly.

## Risk plane

The risk plane overlays funding, inventory, liquidation distance, deadlines, and
portfolio limits. Missing or stale safety metadata is a block, while favorable
metadata is only an input to the decision and not a substitute for strategy
evidence.

## Execution plane

The execution plane owns order lifecycle state, maker-only constraints,
idempotency, cancel/replace decisions, fills, and reconciliation. A strategy
decision is not an execution receipt.

## Evaluation plane

The evaluation plane owns replay, simulation, calibration, out-of-sample
validation, and promotion evidence. Historical data may evaluate a declared
model, but it must not silently become a production prior during cold start.

A change that crosses more than one boundary should expose an explicit typed
contract rather than reaching across modules through shared mutable state.
## Cold-start contract

The fixed M0 policy is a deliberately ungated calibration baseline. Adaptive
production policies must first observe a causal in-run market window before
using volatility, spread, or residual priors for entry. Historical data can
validate a declared policy, but it cannot silently authorize live risk during
cold start.
