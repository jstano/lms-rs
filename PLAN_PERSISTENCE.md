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
- [x] Bare or newtypes: bare `Uuid`
- [x] Stored strings (rule class codes, formula functions, property data keys, enum codes): keep unchanged

## Phase 1: Fix names in `schema.xml`

- [ ] Drop table `job` and `labor_structure.job_class_id`
- [ ] Drop `labor_structure.level_id`; add `labor_structure.is_job` (boolean, required)
- [ ] Change every ID and foreign key column to `type="uuid"` (including `sequence` keys)
- [ ] Check every `job_id` column references `labor_structure` and means the job level
- [ ] Check every `labor_structure_id` column against the convention
- [ ] Add a legacy-to-new table and column name map (needed for data migration)

## Phase 2: Complete `schema.xml`

Copy columns, keys and relations from `taps-schema.xml`, converted to the new names and UUID IDs.

### 2a. Enum definitions
- [ ] Add a definition for every `enumType` referenced in `schema.xml` (it defines none today)
- [ ] Check Rust enum variants and codes against those definitions

### 2b. Required foreign key targets
- [ ] `pay_group`
- [ ] `holiday_type`
- [ ] `flow_pattern`
- [ ] `standard_set`
- [ ] `labor_structure_shift` (legacy `AssignmentShift`)
- [ ] `employee_work_class`
- [ ] `revenue_center_period_standard_set`

### 2c. Rules
- [ ] `rule_item_param` (`RuleItem.params` has nowhere to be stored)
- [ ] `property_rule`
- [ ] `employee_rule`
- [ ] `employee_set_rule`

### 2d. Employee and settings
- [ ] `property_data`
- [ ] `employee_labor_structure` (legacy `EmployeeAssignment`)
- [ ] `certification`
- [ ] `employee_certification`
- [ ] `labor_structure_certification` (legacy `AssignmentCertification`)
- [ ] `salary_dist`

### 2e. Logs and outputs
- [ ] `employee_schedule_label`
- [ ] `post_punch_response_log`
- [ ] `actual_labor_structure_log` (legacy `ActualAssignmentLog`)
- [ ] `employee_alert`
- [ ] `scheduling_shift_audit`
- [ ] `planned_shift_audit`
- [ ] `report_library`

### 2f. Forecasting
- [ ] `calendar_plan`
- [ ] `calendar_plan_date`
- [ ] `business_driver_stat_override` (legacy `KBIStatOverride`)

### 2g. Further dependencies of the tables above
- [ ] `employee_set` (needed by `employee_set_rule`); check whether it needs member tables
- [ ] `master_business_driver_code` (referenced by `business_driver`)
- [ ] Repeat the foreign key check until no required reference points to a missing table

### 2h. Optional ID columns with no target table
For each, add the table or drop the column.

- [ ] `watson_user` (created/approved/changed-by columns)
- [ ] `task_standard`, `setup_task_standard`, `tear_down_task_standard`
- [ ] `unit`, `resource`, `work_content_log`, `planned_event`
- [ ] `manual_check`, `employee_shift_adjustment`, `tip_sub_pool`
- [ ] `state`, `region`, `brand`, `portfolio`, `client`
- [ ] `employee_class`, `earning_category`, `pay_rate_reason`, `reconcile_code`
- [ ] `job_category`
- [ ] `employee_points_excused_reason`, `employee_event_excused_reason`

### 2i. `planner` concepts with no legacy table
For each, design a table or mark it as not persisted.

- [ ] `DistributionSchedule` / `DistributionPattern`
- [ ] `DynamicSpreadStandard`
- [ ] `BusinessDriverValues`
- [ ] `Location` (likely the same as `property`)

## Phase 3: Rename in Rust

Build and test after each crate. Don't run `cargo fmt` over a crate with no `rustfmt.toml`.

- [ ] `forecaster`: `Kbi*` to `BusinessDriver*` (types, traits, fields, modules)
- [ ] `planner`: remove remaining "KBI" mentions outside Java references
- [ ] `planner`: `Job` to `LaborStructure`; check each `job_id` / `assignment_id` against the convention
- [ ] `scheduler`: `Assignment*` to `LaborStructure*`; `assignment_id` to `labor_structure_id`
- [ ] `scheduler`: `job_parent_assignment_id` to a name that follows the convention
- [ ] `scheduler`: `PreScheduleJobclass` to `PreScheduleJob`; its job-level fields to `job_id`
- [ ] All crates: replace any other "jobclass" spelling with "job" (ports, modules, variables, comments)
- [ ] `workrules`: `Assignment*` to `LaborStructure*`; `assignment_id` to `labor_structure_id`
- [ ] Update `DATA_MODEL.md` and `PARITY_AUDIT.md` files with the new names

## Phase 4: UUID IDs

- [x] UUID version for new rows: v7
- [ ] `planner`: replace the UUID newtypes with bare `Uuid`
- [ ] `forecaster`: replace `i32` newtypes and fields with `Uuid`
- [ ] `scheduler`: `i32` IDs to `Uuid`
- [ ] `workrules`: `i32` IDs to `Uuid`
- [ ] Check for logic that relies on integer IDs: ordering, tie-breaks, `0` or `-1` sentinels
- [ ] Record for data migration: an old-`int`-to-UUID map per table, also applied to IDs stored inside JSON rule parameters

## Phase 5: Match Rust types to the schema

For each mismatch, check the Java behaviour, then change either the Rust type or the schema.

- [ ] `employee.hire_date`, `seniority_date`, `pay_group_id`: required in schema, optional in `workrules`
- [ ] `employee_job_status.seniority_date`: required in schema, optional in `workrules`
- [ ] `employee_shift.shift_category_id`: required in schema, optional in Rust
- [ ] `planned_shift.shift_category_id`: required in schema, optional in `scheduler`
- [ ] `pre_schedule.shift_category_id`: required in schema, optional in `scheduler`
- [ ] `hours_distribution.hours_distribution_type_id`: part of the primary key, optional in `workrules`
- [ ] `employee_job_status.pay_type_code`: required in schema, optional in `scheduler`
- [ ] `employee_job_status.contract_hours`: optional in schema and `workrules`, required in `scheduler`
- [ ] `employee_shift_punch.rounded`: optional enum in schema, `bool` in `workrules`
- [ ] Audit every remaining Rust field against its column (only spot-checked so far)
- [ ] Decide whether entities that differ between crates (`Employee`, `EmployeeShift`, `PlannedShift`, `Property`) stay per-crate or move to a shared crate
- [ ] Check which date `workrules` means by `period_end_date`: `property.period_end_date` or `current_pp_end_date`

## Phase 6: Verify and document

- [ ] Compare indexes and min/max limits with legacy
- [ ] Validate `schema.xml`: every relation target and enum type exists
- [ ] Map every port trait method to the tables it reads or writes
- [ ] Find where `time_clock_result.rs` belongs, or mark it as not persisted
- [ ] Correct `PERSISTENCE_ENTITIES.md` (it says `Assignment` was renamed to `labor_structure` in the code)
- [ ] `cargo test --workspace` passes

## Session notes

Newest first. Date, what was done, what was decided, what is left.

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
