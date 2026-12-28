# `forecaster` Data Model — Phase 0

> Ground truth is `taps/forecaster/src/main/java/com/unifocus/watson/server/labor/forecaster/engine/`
> (68 files), read directly — never a local copy. See `PLAN_FORECASTER.md` (repo root) for the full
> phased plan, and `lms-rs-java-port-conventions` / `scheduler-uses-plain-i32-ids-not-id-type`
> memories for prior-art id-strategy decisions this document follows or diverges from.

## 1. Id strategy

Every ID is a UUID newtype from the shared `ids` crate, so that one kind of ID can't be passed as
another. `forecaster` routinely holds several kinds side by side in the same call, such as a
property, a business driver and a standard set.

Where Java uses the ID `0` for "none" (environment, season, calendar plan), the Rust type is an
`Option`. `KBI.propertyID`, `KBI.kbiConfigId` and the other Java `int` keys named in this document
map to these types.

## 2. Enum translations

Straight 1:1 mappings, all pure data with a code/lookup method — translate as Rust enums with a
`from_code`/`code` pair, dropping the Java `ICodeNamePair` ceremony:

| Java | Rust | Notes |
|---|---|---|
| `KBIType` (`INPUT`/`CALCULATED`/`STATISTICAL`/`PERCENT_OF_BASE`, codes `I`/`C`/`S`/`P`) | `BusinessDriverType` | drives `KBI.createKBI()`'s dispatch → becomes the `BusinessDriver` enum's variant selector (§4 of the plan) |
| `KBIMode` (`BUDGET`/`LABOR`, codes `B`/`L`) | `BusinessDriverMode` | selects which SQL column (`BudgetKBITypeCode` vs `LaborKBITypeCode`) a `KBI` loads from — stays relevant at the I/O boundary (Phase 3), not just a display enum |
| `ForecastMode` | `ForecastMode` | `ROOMS`/`REVENUE`/`UPDATE_SYS`/`UPDATE_FST`/`UPDATE_ACT`/`ACTUAL` — orchestrator dispatch (Phase 4); confirm exact variant set when reading `ForecastMode.java` in Phase 4 |
| `KBIStatType` | `BusinessDriverValueType` | value-kind selector (`computeValue(date, statType)`) — confirm variants when reading `KBIStatType.java` in Phase 2 |
| `StatOpType` | `StatOpType` | regression/past-average/TAES dispatch key (Phase 2) |
| `PropertyStandardSetType` | `PropertyStandardSetType` | confirm variants in Phase 3 |

`KBIType::getKBIType(code)` throws `IllegalArgumentException` on an unknown code; the Rust
`from_code` returns `Option<BusinessDriverType>` (or a `ForecasterError` variant at call sites that need to
propagate a failure) rather than panicking — same spirit as `planner`/`scheduler`'s "no panics in
the pure core" rule.

## 3. `KBICode` — resolution, not a domain entity

`KBICode` (formula-engine helper, not a `KBI` subtype) parses `#code[offset]` syntax and resolves a
`kbiCode: String` to a `BusinessDriverId` via `KBIList.getKBI(code)` first, falling back to a raw SQL lookup
(`select ID from KBI where PropertyID = ? and Code = ?`) only when the in-memory list misses it.
Port as a plain struct: `{ business_driver_code: String, business_driver_id: BusinessDriverId, day_offset: i32 }`, with the id
resolution modeled as a function taking a business-driver-lookup capability (either the already-
loaded `BusinessDriverList` in Phase 1/2, or a port trait method in Phase 3) rather than embedding SQL — this
is the same "narrow port trait, typed parameters" treatment the plan calls out for the I/O boundary
generally.

## 4. `ForecasterError`

Following `planner`'s `GenerationError` precedent
(`planner/src/workcontent/generators/error.rs`): one crate-wide enum, `Display` + `std::error::Error`
impls, no `thiserror` dependency added. Replaces `KBIComputeException` (carries a business driver code + message
— e.g. `KBICode`'s "unable to find the business driver in the database" and "unable to locate the day offset
bracket" sites), `InvalidDateException`, and `DataAccessException`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForecasterError {
    /// `KBIComputeException` — carries the business driver code of the formula being evaluated when the
    /// failure occurred, plus a message (Java attaches `formula.kbi.getCode()` at every throw site).
    BusinessDriverCompute { business_driver_code: String, message: String },

    /// `InvalidDateException`.
    InvalidDate { message: String },

    /// `DataAccessException` — surfaced through the I/O port traits (Phase 3); kept as a variant
    /// here rather than a raw `Box<dyn Error>` so the pure phases (1-2) stay dependency-free.
    DataAccess { message: String },
}
```

Exact shape (especially whether `DataAccess` needs a source-error field) will firm up once Phase 3
enumerates real port-trait error returns — noted here as the starting point, not a final signature.

## 5. Module layout

```
forecaster/src/
  lib.rs           re-exports; crate-level docs
  DATA_MODEL.md     (this file)
  PARITY_AUDIT.md
  formula/          Phase 1 — FormulaReader, FormulaToken AST, Operation, Function dispatch,
                     KBICode, KBIFormula
  business_driver/              Phase 2 — BusinessDriverType/BusinessDriverMode/StatOpType/BusinessDriverValueType/ForecastMode enums, the
                     BusinessDriver enum (Input/Calculated/Statistical/PercentOfBase)
  analyzers/         Phase 2 — RStats, RegressionAnalyzer, TAESCalculator/TAESAnalyzer/TAESResult,
                     PastAverageAnalyzer/PastAverageFunction, SameDayLastMonthFunction,
                     PercentOfBaseKBIAnalyzer, StatisticalKBIAnalyzer
  io/               Phase 3 — ports.rs (BusinessDriverLoaderPort, BusinessDriverStatReaderPort, BusinessDriverStatWriterPort,
                     FinancialYearPeriodPort, RevenueCenterConfigPort, MarketSegmentConfigPort,
                     CalendarPlanPort)
  engine/           Phase 4 — ForecasterError, run_forecast orchestrator, checkMarketSegments/
                     checkRevenueCenters
```

`BusinessDriverId`/`PropertyId`/`BusinessDriverConfigId`/`StandardSetId` (§1) live in `lib.rs` or a small
top-level `ids.rs` — shared across every module above, not owned by any one phase.

## 6. Deviation: no Java test suite to transcribe

`src/test/java` and `src/test/groovy` under `taps/forecaster` are configured (Groovy/Spock,
`framework-test`) but contain **zero files** — confirmed by directory listing. Every other crate
ported so far (`planner`, `scheduler`, `workrules`) followed a `java_parity_tests` convention:
transcribe the existing Java/Groovy test suite 1:1 as the Rust suite's starting point. That
convention does not apply here; there is nothing to transcribe.

Instead, tests must be hand-derived directly from reading the algorithm:
- **Phase 1** (formula parser/evaluator): construct formula strings by hand (`#code[0] + @AVG(...)`
  etc.), stub business driver values, and hand-compute the expected result.
- **Phase 2** (regression/TAES): synthetic time series with manually-computed expected regression
  coefficients / TAES-smoothed values (the highest-value place to invest test effort, per the plan,
  since these are the least mechanical translations — `RStats`' fixed-size matrix bounds and
  `TAESCalculator`'s alpha/beta grid search are both easy to get subtly wrong without a reference
  suite to catch it).

This is a real gap relative to prior crates, not a shortcut — call it out again in PR/review context
whenever `forecaster` test coverage is discussed.
