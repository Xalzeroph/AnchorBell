# Binance exchange contract

This document is the explicit exchange-side contract for AnchorBell. It describes
what the Binance adapter must establish before a decision can cross into
execution. It is an execution-validity contract, not profitability evidence.

## Authoritative inputs

| Concern | Required authority | Runtime consequence |
| --- | --- | --- |
| Instrument identity | `exchangeInfo` and the reviewed instrument registry | Unknown, inactive, or non-TradFi perpetual symbols are ineligible. |
| Price lattice | `PRICE_FILTER` | Prices are integer-normalized to the exchange tick; a directionally unsafe rounding is rejected. |
| Quantity lattice | `LOT_SIZE` | Quantity is normalized to the step and bounded by min/max quantity. |
| Minimum notional | `MIN_NOTIONAL` | A quote below the exchange minimum is rejected; risk capacity cannot be silently exceeded to satisfy it. |
| Dynamic price band | `PERCENT_PRICE` | The executable quote must remain inside the current multiplier band. |
| Market state | book ticker, mark price, index price, and funding metadata | Missing, stale, contradictory, or future observations fail closed for new risk. |
| Session anchor | verified external equity close plus its FX/corporate-action transform | Binance index/mark data is evidence about the futures market, never a replacement anchor. |

Precision fields alone do not establish execution eligibility. The typed filter
set must be complete and observed within its validity interval.

## Order semantics

Normal entry and reduction intents are maker-first, post-only intents. A quote
that would cross the book is not “more executable”; it violates the intended
maker contract and must be rejected or repriced.

The emergency taker path is a separate risk action. It may only reduce an
already-held position, must remain bounded by the registered policy and current
opposing liquidity, and must be audited as an emergency action. It cannot create
new exposure or serve as a second alpha strategy.

## Time and causality

Exchange event time orders market facts and controls signal age. Local receipt
time records transport latency and controls exchange-arrival behavior. They are
not interchangeable.

Signed requests must obey Binance timestamp and receive-window rules. A future,
expired, or causally ambiguous market or metadata observation cannot be used to
authorize new risk. Cancel/replace and fill handling must preserve the
distinction between intent, exchange acknowledgement, and execution receipt.

## Funding and close deadlines

Funding metadata is not equivalent to zero when absent. Unknown, stale, special,
or contradictory funding state blocks new risk unless an already latched
reduce-only cleanup decision remains valid. The external close/session deadline
has the same fail-closed precedence: a maker quote is not a guarantee of
flattening, and residual exposure must remain visible if it does not fill.

## Request budgets and environments

Public REST calls are admitted through weighted request classes and bounded
concurrency. A retry must not erase the original observation time or make a
failed refresh appear fresh.

Testnet and production endpoints, credentials, and order permissions remain
separate. Public-data smoke tests and simulation never submit orders. Production
order submission requires the independent explicit safety gates documented by
the deployment policy.

These rules are part of the model boundary: strategy math can propose an
intent, but only the exchange contract can determine whether that intent is
admissible for the selected environment.
