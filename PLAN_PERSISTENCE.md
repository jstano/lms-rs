# Plan: close the schema, naming and type gaps before persistence

## Context

The Rust crates have no database code yet. `schema/schema.xml` defines 75 tables. An analysis
of the crates' entities and port traits against it, and against the legacy
`schema/taps-schema.xml`, found missing tables, mixed naming, mixed ID types and Rust types
that disagree with the schema. This plan fixes those. Writing the persistence layer itself is
out of scope.

For the 75 existing tables, column type, nullability, length, scale and primary/unique keys
match legacy, apart from renames. The Phase 0 decisions end that match: IDs become UUIDs and
the labor level and master job concepts change. Indexes and min/max limits were not compared, and Rust
fields were only spot-checked.

## How to resume

Start a fresh session and say: **"Do the next unchecked item in `PLAN_PERSISTENCE.md`."**

### Rules for each session

- Work in the main session, one item at a time. No subagents and no parallel execution.
- Do phases in order. Don't start renaming until Phase 0 is finished.
- One chunk per session: a phase, or one crate or table group within a phase.
- Run the tests, then tick the boxes. Tick only what is done and verified.
- Record decisions, surprises and unfinished work under [Session notes](#session-notes).
- Commit only when asked. Commit and clear the session before starting the next chunk.

### Analyze before changing anything

For each chunk:

1. Read the plan's Context, naming convention and Session notes.
2. Check that the items still describe the code and schema. The plan is a snapshot and may be wrong.
3. Read the affected files and, where behaviour or meaning is in question, the Java source.
4. Report what will change, which files, anything that contradicts the plan, and open questions.
5. Wait for approval before editing.

If the analysis shows an item is wrong or missing, fix the plan first.

### Before the first change

The `workrules` holiday eligibility work was uncommitted when this plan was written. Commit it
first, so the renames aren't mixed with it.

### Where things are

| What | Path |
|---|---|
| Schema to edit | `schema/schema.xml` |
| Legacy schema (reference, don't edit) | `schema/taps-schema.xml` |
| Java source | `~/workspace/taps` |
| Table to Java entity map | `PERSISTENCE_ENTITIES.md` (its rename notes are not reflected in code) |

### Commands

```bash
cargo test -p forecaster    # or planner, scheduler, workrules
cargo test --workspace      # before ticking the last item of a phase
```

## Naming convention

| Concept | Name in schema | Name in Rust |
|---|---|---|
| Legacy `KBI` | `business_driver` | `BusinessDriver` |
| Legacy `Assignment` | `labor_structure` | `LaborStructure` |
| Legacy `MasterJob` (table `job`) | removed | removed |
| Legacy `LaborLevel` | removed; `labor_structure.is_job` | `is_job` |
| Job-level reference (legacy `JobID`, `JobclassID`) | `job_id` -> `labor_structure` | `job_id` |
| Other reference | `labor_structure_id` -> `labor_structure` | `labor_structure_id` |

"Jobclass" in any form (`Jobclass`, `JobClass`, `job_class`, `job-class`) becomes "job" in
schema and Rust names and prose. Only references to legacy Java classes, tables and columns
keep their original spelling.

`master_department` and `master_division` are removed: don't add them, and drop any column
that references them when copying tables.

`labor_structure_id` means a node below the job only where the table also has `job_id`
(and is null for job-level work). Elsewhere it can be any node.

## Phase 0: Decisions and checks

- [x] Confirm the naming convention above
- [x] Check in `taps` that `JobID` is the job-level node and `AssignmentID` a node under it (verified)
- [x] Java-derived type names: rename `Assignment` to `LaborStructure` everywhere and note the Java name in a doc comment. `Job*` names that mean the job level stay.
- [x] ID type: UUID in the schema and all crates
- [x] Bare or newtypes: newtypes around `Uuid` (changed in Phase 4; was bare `Uuid`)
- [x] Stored strings (rule class codes, formula functions, property data keys, enum codes): keep unchanged

## Phase 1: Fix names in `schema.xml`

- [x] Drop table `job` and `labor_structure.job_class_id`
- [x] Drop `labor_structure.level_id`; add `labor_structure.is_job` (boolean, required)
- [x] Change every ID and foreign key column to `type="uuid"` (including `sequence` keys)
- [x] Check every `job_id` column references `labor_structure` and means the job level
- [x] Check every `labor_structure_id` column against the convention

## Phase 2: Complete `schema.xml`

Copy columns, keys and relations from `taps-schema.xml`, converted to the new names and UUID IDs.

Add a table or column only when the Rust code needs it; otherwise drop the column that refers to
it. The lists below are candidates to check against that rule, not a list to copy in full.

### 2a. Enum definitions
- [x] Add a definition for every `enumType` referenced in `schema.xml` (it defines none today)
- [x] Check Rust enum variants and codes against those definitions

### 2b. Required foreign key targets
- [x] `pay_group`
- [x] `holiday_type`
- [x] `flow_pattern`
- [x] `standard_set`
- [x] `labor_structure_shift` (legacy `AssignmentShift`)
- [x] `employee_work_class`
- [x] `revenue_center_period_standard_set`

### 2c. Rules
- [x] `rule_item_param` (`RuleItem.params` has nowhere to be stored)
- [x] `property_rule`
- [x] `employee_rule`
- [x] `employee_set_rule`

### 2d. Employee and settings
- [x] `property_data`
- [x] `employee_labor_structure` (legacy `EmployeeAssignment`)
- [x] `certification`
- [x] `employee_certification`
- [x] `labor_structure_certification` (legacy `AssignmentCertification`)
- [x] `salary_dist`

### 2e. Logs and outputs
- [x] `employee_schedule_label`
- [x] `post_punch_response_log`
- [x] `actual_labor_structure_log` (legacy `ActualAssignmentLog`)
- [x] `employee_alert`
- [x] `scheduling_shift_audit`
- [x] `planned_shift_audit`
- [x] `report_library`

### 2f. Forecasting
- [x] `calendar_plan`
- [x] `calendar_plan_date`
- [x] `business_driver_stat_override` (legacy `KBIStatOverride`)

### 2g. Further dependencies of the tables above
- [x] `employee_set` (needed by `employee_set_rule`); check whether it needs member tables
- [x] `master_business_driver_code` (referenced by `business_driver`)
- [x] Repeat the foreign key check until no required reference points to a missing table

### 2h. Optional ID columns with no target table
Drop the column unless the Rust code needs the table.

- [x] `watson_user` (created/approved/changed-by columns): users are external; keep the columns, no table
- [x] `task_standard`, `setup_task_standard`, `tear_down_task_standard`
- [x] `unit`, `work_content_log`, `planned_event`
- [x] `manual_check`, `tip_sub_pool` dropped; `employee_shift_adjustment` added
- [x] `state`, `region`, `brand`, `portfolio`, `client`
- [x] `employee_class`, `earning_category`, `pay_rate_reason`, `reconcile_code`
- [x] `job_category`
- [x] `employee_points_excused_reason`, `employee_event_excused_reason`
- [x] `shift_change_reason` (`employee_shift_request` change reason columns)

### 2i. `planner` concepts with no legacy table
For each, design a table or mark it as not persisted.

- [x] `DistributionSchedule` / `DistributionPattern`: `flow_plan` / `flow_pattern` and `flow_pattern_period`
- [x] `DynamicSpreadStandard`: `dynamic_spread_standard`; observed volumes in `dynamic_spread_value`
- [x] `BusinessDriverValues`: `business_driver_stat`
- [x] `Location`: `property`

## Phase 3: Rename in Rust

Build and test after each crate. Don't run `cargo fmt` over a crate with no `rustfmt.toml`.

- [x] `forecaster`: `Kbi*` to `BusinessDriver*` (types, traits, fields, modules). `StatKbiType` becomes `BusinessDriverStatType`; `KbiStatType` is a different concept and needs another name
- [x] `forecaster`: remove the unused `unit_id` field and `UnitId` (the column is gone)
- [x] `planner`: remove remaining "KBI" mentions outside Java references
- [x] `planner`: replace `Location` and `LocationId` with `PropertyId`
- [x] `planner`: `DistributionPattern` to `FlowPattern` and `DistributionSchedule` to `FlowPlan`, with their ID types and fields
- [x] `planner`: keep `Job` (it is the job level); check each `job_id` / `assignment_id` against the convention
- [x] `scheduler`: `Assignment*` to `LaborStructure*`; `assignment_id` to `labor_structure_id`
- [x] `scheduler`: `job_parent_assignment_id` to a name that follows the convention
- [x] `scheduler`: `PreScheduleJobclass` to `PreScheduleJob`; its job-level fields to `job_id`
- [x] All crates: replace any other "jobclass" spelling with "job" (ports, modules, variables, comments)
- [x] `workrules`: `Assignment*` to `LaborStructure*`; `assignment_id` to `labor_structure_id`
- [x] Update `DATA_MODEL.md` and `PARITY_AUDIT.md` files with the new names

## Phase 4: UUID IDs

- [x] UUID version for new rows: v7
- [x] `planner`: keep the ID newtypes; generate v7
- [x] Add a shared crate `ids` for the ID newtypes and move `planner`'s into it. Add `from_uuid`,
  `uuid` and `Ord`, so stored IDs can be loaded and sorted, and `LaborStructureId`
- [x] `forecaster`: `i32` newtypes and fields to the shared `Uuid` newtypes
- [x] `scheduler`: `i32` IDs to the shared newtypes
- [x] `workrules`: `i32` IDs to the shared newtypes
- [x] Check for logic that relies on integer IDs: ordering, tie-breaks, `0` or `-1` sentinels

## Phase 5: Match Rust types to the schema

For each mismatch, check the Java behaviour, then change either the Rust type or the schema.

- [x] `employee.hire_date`, `seniority_date`, `pay_group_id`: required in schema, optional in `workrules` (`hire_date` is also optional in `scheduler`)
- [x] `employee_job_status.seniority_date`: required in schema, optional in `workrules`
- [x] `employee_shift.shift_category_id`: required in schema, optional in Rust
- [x] `planned_shift.shift_category_id`: required in schema, optional in `scheduler`
- [x] `pre_schedule.shift_category_id`: required in schema, optional in `scheduler`
- [x] `hours_distribution.hours_distribution_type_id`: part of the primary key, optional in `workrules`
- [x] `employee_shift.property_id`, `hours_distribution.property_id`: required in schema (part of the primary key for distributions), optional in `workrules`
- [x] `employee_job_status.pay_type_code`: required in schema, optional in `scheduler`
- [x] `employee_job_status.contract_hours`: optional in schema and `workrules`, required in `scheduler`
- [x] `employee_shift_punch.rounded`: optional enum in schema, `bool` in `workrules`
- [x] `flow_pattern.total_actual`: decimal in schema, `i32` `total_units` in `planner`
- [x] `flow_plan.start_date`, `end_date`: required in schema, missing in `planner`
- [ ] Audit every remaining Rust field against its column (only spot-checked so far). Known: `planner` `PlannedShift` has no `shift_category_id`
- [ ] Decide whether entities that differ between crates (`Employee`, `EmployeeShift`, `PlannedShift`, `Property`) stay per-crate or move to a shared crate
- [ ] Check which date `workrules` means by `period_end_date`: `property.period_end_date` or `current_pp_end_date`

## Phase 6: Verify and document

- [ ] Compare indexes and min/max limits with legacy
- [ ] Validate `schema.xml`: every relation target and enum type exists
- [ ] Map every port trait method to the tables it reads or writes
- [ ] Check which `business_driver_stat` value (estimate, forecast, adjusted, actual) fills `planner` `BusinessDriverValues`, and its decimal to `i32` conversion
- [ ] Find where `time_clock_result.rs` belongs, or mark it as not persisted
- [ ] Correct `PERSISTENCE_ENTITIES.md` (it says `Assignment` was renamed to `labor_structure` in the code; it maps `planner`'s `job.rs` to `MasterJob`, but `Job` is the job-level `labor_structure` node; it says `MasterJob` became table `job`, now removed)
- [ ] `cargo test --workspace` passes

## Session notes

Newest first. Date, what was done, what was decided, what is left.

### 2026-12-30: Phase 5, `flow_plan.start_date` and `end_date`

- Decided: the schema is right, so `planner` `FlowPlan` gained both, as required fields.
- They don't restrict `pattern_for_date`: Java picks the pattern by day of week alone.
- Left: the rest of Phase 5.

### 2026-12-30: Phase 5, `flow_pattern.total_actual`

- Decided: the Rust type is right, so the column is now `int` (legacy `decimal(19,4)`; Java maps it
  to `int`). `planner` `total_units` is renamed to `total_actual`.
- Left: the rest of Phase 5.

### 2026-12-30: Phase 5, `employee_shift_punch.rounded`

- Decided: the column stays an optional enum, so the `workrules` `bool` became `Option<Rounded>`.
  Java's `NONE` is `Rounded::NotRounded`.
- The `bool` was a port error: no Java rounding rule sets the field.
- Left: the rest of Phase 5.

### 2026-12-30: Phase 5, `employee_job_status.pay_type_code` and `contract_hours`

- Decided: `pay_type_code` stays required, so the `scheduler` field lost its `Option`.
  `with_pay_type` is gone; `EmployeeJobStatus::test` is hourly with no contract hours.
- Decided: `contract_hours` stays optional, so the `scheduler` field became `Option<f64>`. The
  contract filters read `None` as zero hours, as Java does.
- Java's `NullableDouble` type reads NULL as `0.0` and writes `0.0` as NULL.
- Fixed a port bug: the `workrules` contract daily rate rule panicked on contract days with no
  contract hours. Java prices it at zero.
- For the field audit: look for other `NullableDouble` columns, where NULL and zero are the same.
- Left: the rest of Phase 5.

### 2026-12-30: Phase 5, `property_id` on employee shifts and hours distributions

- Decided: the schema is right (Java's shift always takes its job's property), so both `workrules`
  fields lost their `Option`. `EmployeeShift::new` takes the property.
- Fixed a port bug: the missing-break rule's temporary shift had no property.
- Removed the "no property" branches in the rules, and the one test of them.
- `EmployeeShift::test` supplies a property; `with_property_id` overrides it.
- For the field audit: `scheduler` `EmployeeShift` and `HoursDistribution` have no property field.
- Left: the rest of Phase 5.

### 2026-12-30: Phase 5, `hours_distribution.hours_distribution_type_id`

- Decided: the schema is right, so the `workrules` field lost its `Option`. `scheduler`'s
  `HoursDistribution` has no type ID, so it is unchanged.
- The one production distribution with no type was the throwaway one `shiftdifferenceot` hands a
  rate rule to price; it now has the Overtime type. No rate rule reads it.
- Added the `property_id` item: it has the same mismatch. Phase 4 made it optional on purpose, and
  without a property, hours are not split by work week and a schedule change is not permitted.
- Left: the rest of Phase 5.

### 2026-12-28: Phase 5, shift category on `employee_shift`, `planned_shift`, `pre_schedule`

- Done as one chunk, since employee shifts take their category from the other two.
- Decided: the columns stay required, and the fields in `scheduler` and `workrules` lost their
  `Option`.
- Ported Java's fallback to the property's default category in `scheduler`, where regular and
  variable scheduling created shifts with none.
- Decided: `scheduler` `Property` requires `default_shift_category_id`, although the column is
  optional. A loader should fail on a property without one.
- Decided: the missing-break rule's temporary shift takes the property default, through the new
  `workrules` `DefaultShiftCategoryPort` (Java gives it none).
- Tests that don't care use the `test` constructors.
- Left: the rest of Phase 5.

### 2026-12-27: Phase 5, `employee_job_status.seniority_date`

- Decided: the schema is right (legacy has it required), so the `workrules` field lost its
  `Option` and `EmployeeJobStatus::new` takes it; `with_seniority_date` is gone. `scheduler`
  already had it required. No behaviour change: nothing in `workrules` reads it.
- Tests that don't care use `EmployeeJobStatus::test` (date 2000-01-01).
- Left: the rest of Phase 5.

### 2026-12-27: Phase 5, `employee` hire date, seniority date and pay group

- Decided: the schema is right (legacy has all three required), so the Rust fields lost their
  `Option`, in `workrules` and, for `hire_date`, in `scheduler`.
- `workrules` `Employee::new` takes all three; `with_dates` and `with_pay_group_id` are replaced
  by `with_birth_date`. Tests that don't care use `Employee::test` (dates 2000-01-01).
- Removed the missing-hire-date branches in four rules and that half of divergence 155.
- Left: the rest of Phase 5.

### 2026-12-27: Phase 4, integer-ID check. Phase 4 is done

- No code compares IDs with `0`, `-1` or nil, or relies on their numeric value.
- Removed the last sentinel: `scheduler` `EmployeeShift::new` takes the employee ID, which
  replaces `with_employee_id`.
- `scheduler` `EmployeeList`, `JobList` and the job schedule logs are `BTreeMap`s, so equal names
  keep ID order instead of changing from run to run.
- ID order is used by holiday matching (date, ID) and the missing salary distribution rule (job
  ID, start date). v7 IDs sort by creation time, so both stay as they were.
- Left: Phase 5 onward.

### 2026-12-27: Phase 4, `workrules`

- All IDs are `ids` newtypes. The seeded `hours_distribution_type` IDs match `schema.xml`.
- Decided: don't copy Java where Rust has a better way. "Not set" is `Option`, not a nil UUID or
  `0`, and a rule with no earning type configured creates no earning. The divergences are under
  "IDs are UUIDs" in `workrules/src/PARITY_AUDIT.md`.
- Rule parameters and pay-set JSON now hold IDs as UUID strings.
- Fixed a port bug: split shifts all had ID `0`.
- Rule tests that don't care which earning type is configured use `RuleParams::or_nil_id`.
- Left: the integer-ID check. Known to look at: distribution type IDs no longer sort as
  regular, overtime, double time (the seeds put double time first). Only test helpers sorted on
  them; check nothing else does.

### 2026-12-27: Phase 4, `scheduler`

- All IDs are `ids` newtypes. Added `EmployeeId`, `EmployeeShiftId`, `ShiftCategoryId`,
  `DayOffPlanId`, `PreScheduleId`, and `JobId` into `LaborStructureId`.
- Fixed a port bug: new shifts shared ID `0`, so they were never checked against each other.
  They get a v7 ID when created, and `PlannedShift::is_new` replaces the `id == 0` test.
- `GenerateSchedulesParameters`: `division_id` dropped; `department_id` and `job_id` are
  `Option`.
- `EmployeeShift::new` holds a nil `EmployeeId` until `with_employee_id`, as it held `0` before.
- Left: `workrules`, then the integer-ID check.

### 2026-12-27: Phase 4, `forecaster`

- All IDs are now `ids` newtypes, including the former bare `i32` ones. Added
  `BusinessDriverConfigId`, `BusinessDriverSetId`, `CalendarPlanId`, `RevenueCenterPeriodId`,
  `RevenueCenterPeriodStandardSetId`, `SeasonId`, and `from_u128` for fixed test IDs.
- The `0` "none" values for environment, season and calendar plan are now `Option`. A persistence
  layer maps a missing row or NULL to `None`.
- Left: `scheduler` onward.

### 2026-12-27: Phase 4, `ids` crate

- `ids` holds `planner`'s 16 newtypes and `LaborStructureId`. `planner` imports them as
  `ids::JobId`; `domain/property.rs` held only an ID, so it is gone.
- Every ID has `new` (v7), `from_uuid`, `uuid` and `Ord`. Each crate adds its own further IDs to
  `ids` when it adopts it.
- `JobId` and `LaborStructureId` have no conversion between them yet; add one where code treats a
  job as any node.
- Left: `forecaster` onward.

### 2026-12-27: Phase 4, newtypes kept

- Decided: keep ID newtypes, so the compiler catches swapped IDs. This replaces the Phase 0
  "bare `Uuid`" decision. All four crates share them through one new crate.

### 2026-12-27: Phase 3, `.md` files. Phase 3 is done

- Updated Rust names in the `DATA_MODEL.md` and `PARITY_AUDIT.md` files. Java names are unchanged.
- In `planner` `DATA_MODEL.md`, also dropped the proposed `LaborLevel` and `Unit` entities and
  `unit_id`, in favour of `LaborStructure.is_job`. The rest of that design was not checked against
  `schema.xml`.
- Not updated: `DATA_MODEL-original.md`, the `*_PLAN.md` files and `PERSISTENCE_ENTITIES.md`
  (the last has a Phase 6 item).
- Left: Phase 4 onward.

### 2026-12-27: Phase 3, `workrules`

- `Assignment*` is now `LaborStructure*`, `assignment_id` is `labor_structure_id`, and the
  `job_level` flag is `is_job`. No behaviour change.
- Decided: text users see says "job" ("Job Selection" is the rule name). Stored strings such as
  `ASSIGNMENT_SELECTION_PPR` and `AssignmentSelectionRuleConfig` are unchanged.
- For Phase 5: some post-punch rules use `PunchLog` / `RawPunchLog` `labor_structure_id` as a job
  ID (matching a shift's job, or filling an earning's `job_id`), as Java does.
- For Phase 5: `workrules` `EmployeeShift` has no `labor_structure_id`, although the table does.
- Left: the `.md` updates, the last Phase 3 item.

### 2026-12-27: Phase 3, `scheduler`

- `Assignment*` is now `LaborStructure*`, `PreScheduleJobclass` is `PreScheduleJob`, and
  `job_parent_assignment_id` is `job_parent_labor_structure_id`.
- `JcSortOrderType` is now `JobSortOrderType`, with `LaborStructureOrder` / `LaborStructureRank`
  variants. That was the last "jobclass" spelling outside Java references in any crate.
- Decided: messages say "job" where Java says "assignment". The `res_assignmentViolation` key is
  unchanged.
- Left: `workrules`, then the `.md` files. A `scheduler` doc comment still cites
  `workrules::entity::assignment`; rename it with `workrules`.

### 2026-12-27: Phase 3, `planner`

- `kbi_related_results` is now `advanced_results`. `Location` / `LocationId` are now `PropertyId`
  (`domain/property.rs`). `Distribution{Pattern,Schedule}` are now `FlowPattern` / `FlowPlan`.
- Decided: `PlannedShift.assignment_id` is now `labor_structure_id: Option<Uuid>`, and neither
  shift creator sets it, because `planner` only plans job-level work. They used to set the job ID.
- For Phase 5: `work_content.labor_structure_id` has no field in `planner` `WorkContent`.
- Left: `scheduler` onward.

### 2026-12-27: Phase 3, `forecaster`

- Renamed `Kbi*` to `BusinessDriver*`, including modules and files, and removed `UnitId` / `unit_id`.
- Decided: `KbiStatType` is now `BusinessDriverValueType` (module `value_type`, variables
  `value_type`); `StatBusinessDriver.stat_type` holds the `BusinessDriverStatType`.
- Decided: error messages say "business driver", so they differ from Java's.
- Unchanged: the `READKBI`, `READLABORKBI` and `READBUDGETKBI` formula keywords, Java references
  in comments, and the two `.md` files in `forecaster/src/` (last Phase 3 item).
- Left: `planner` onward.

### 2026-12-27: `planner` concepts with no legacy table (2i)

- All four map to existing tables; `schema.xml` is unchanged. Phase 2 is done.
- Decided: `planner` takes the schema and Java names, `FlowPattern` and `FlowPlan` (Phase 3).
- Confirmed: `business_driver.unit_id` stays removed, with no `unit` table.
- Left: Phase 3 onward.

### 2026-12-27: optional ID columns (2h)

- Dropped every column listed in 2h. `task_standard` columns are the four on `work_content`;
  `recurring_task_standard` stays.
- Added `employee_shift_adjustment` (`workrules` creates adjustments), with relations from both
  `reallocated_from_adjustment_id` columns and the `ShiftAdjustSourceType` and `ShiftAdjustType`
  enums (the Java enum is `ShiftAdjustSource`). `workrules` has no source enum or adjustment entity yet.
- Dropped `business_driver.unit_id` although `forecaster` declares the field: nothing reads it.
  The field goes in Phase 3.
- With `client_id` gone, `property.name`, `code` and `alt_code` are unique across all properties.
- Left: 2i.

### 2026-12-27: foreign key check (2g)

- No required column refers to a missing table, and every relation target exists.
- Decided: users are external to this schema. User ID columns (`*_by_user_id`, `*_by`,
  `watson_user_id`) stay as plain `uuid` with no `watson_user` table, because `workrules` needs the
  IDs but not the table.
- Added the missing `pre_schedule.shift_category_id` relation (`enforce`; legacy has none).
- Audit and log references (`scheduling_shift_audit` job and labor structure,
  `planned_shift_audit.planned_shift_id`, `taes_calculation_log.business_driver_id`) stay without
  relations, as in legacy, so history survives deletes.
- Added `shift_change_reason` to 2h.
- Left: the rest of 2h, then 2i.

### 2026-12-27: enum definitions (2a)

- `schema.xml` defines all 62 enum types and validates against its XSD. Codes are unchanged from
  legacy. `JCSortOrderType` is now `JobSortOrderType`; `KBI` and `ASSIGNMENT` value names are
  renamed; `EarningImportSource` stores its value names.
- Decided: where legacy and Java disagree, follow Java. Left out `RuleType` `ES`,
  `EmployeeAvailType` `SA`/`SU` and `PunchIDMethodType` `xpBadgeNo`.
- `planner` and `scheduler` persisted enums have `code` / `from_code` (`coded.rs`), tested
  against `schema.xml`. `forecaster` and `workrules` codes were compared once and have no such test.
- Fixed: `scheduler` `EmployeeType` had three placeholder variants in the wrong sort order.
- `planner` `StandardType::EVENT_RELATED` added; generating it returns
  `EventRelatedNotSupported`. The event-related generator is not ported.
- Not changed: `forecaster` `KbiType` has no `SEPARATE` (a config-level value; the engine reads the
  budget and labor types) and `MarketSegmentType` is a formula argument, as in Java.
- Left: 2g foreign key check, 2h, 2i.

### 2026-12-23: missing tables added (2b to 2g)

- Added 40 tables from `taps`, chosen from the Rust entities and port traits, and 31 relations
  from existing columns to them. `schema.xml` now has 107 tables and validates against its XSD.
- Beyond the lists in this plan: `labor_structure_shift_detail`, `season`, `season_period`,
  `taes_calculation_log`, `dynamic_spread_standard`, `dynamic_spread_value`,
  `accrual_projection`, `accrual_applied_audit`, `employee_shift_error`,
  `employee_shift_request` and `employee_shift_request_detail`.
- `employee_set` needs no member tables: membership is its `criteria` text.
- Columns were copied whole, not checked one by one against the Rust code (Phase 5).
- Left open: `created_by_user_id` / `changed_by_user_id` are required and point to
  `watson_user`, which is not in the schema (2h). Enum definitions (2a). 2i.

### 2026-12-23: unused tables removed

- Removed `schedule_group`, `tk_code`, `work_content_detail`, `market_group`, `time_clock`,
  `time_clock_labor_structure_restriction` and `employee_time_clock_restriction`, with
  `market_segment.market_group_id` (and its unique key) and the two `time_clock_id` columns.
  `schema.xml` now has 67 tables. Don't add them back in Phase 2.
- 2a no longer needs `ClockType`, `ConnectionType`, `GPSValidationModeType` or
  `WorkContentDetailType`.
- Kept although no Rust code uses them yet: `employee_points`, `employee_event`,
  `employee_event_document_template` and `employee_status_reason`.

### 2026-12-23: Phase 1 done

- `level_id` replaced by `labor_structure.is_job`. All ID columns are `uuid`; the seeded
  `hours_distribution_type` rows have fixed v7 IDs.
- Decided: `lms-rs` has never been deployed and no data will be imported from `taps`. No name
  map and no old-to-new ID map. Nothing needs to stay compatible.
- Decided: Phase 2 adds only what the Rust code needs.
- Removed `employee.portal_user_id`. `import_id` is now the `import_source_code` enum
  (`GUI`, `SINGLE_PROPERTY`; define `EarningImportSource` in 2a). `time_clock.reader_id` and
  `property.weather_location_id` are strings.
- Deferred: reporting, including division and department levels and level names. Nodes above
  the job stay as unlabelled parents (`scheduler` uses a job's parent as its department).
- Open: whether to revisit the Phase 0 decision to keep stored strings unchanged.
- Left: Phase 2 onward.

### 2026-12-23: Phase 1, `job` table

- Dropped table `job`, `labor_structure.job_class_id` and its relation. `schema.xml` now has 74 tables.
- `ProductivityUnitType` was used only by `job`, so 2a does not need to define it.
- `planner`'s `Job` is the job level, so it keeps its name (Phase 3 line changed).
- Left: the rest of Phase 1.

### 2026-12-23: Phase 0 done

- Committed the holiday eligibility work (`4099c4d`).
- `JobID` verified as job level: `Assignment.getJob()` walks up to the first `isJob` level, and
  `PlannedShiftCreator` sets `AssignmentID` only for nodes with no level.
- Dropping `LaborLevel` loses the per-property level names ("Department", "Job") and the rule
  that all jobs sit at one depth. Java also compares depth (`JobDTO.JOB_LEVEL`); in Rust, find
  the job by walking parents to `is_job`.
- `master_department` and `master_division` are removed (only the `job` table referenced them in
  `schema.xml`).
- "Jobclass" in any form becomes "job".
- Left: Phase 1 onward.
