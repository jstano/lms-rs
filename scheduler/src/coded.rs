//! Stored codes for enums that are persisted, matching the definitions in `schema/schema.xml`.

/// Adds `ALL`, `code` and `from_code` to a fieldless enum. The `match` in `code` makes leaving a
/// variant out a compile error.
macro_rules! coded {
    ($name:ident { $($variant:ident => $code:literal),+ $(,)? }) => {
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The value stored in the database.
            pub fn code(self) -> &'static str {
                match self {
                    $(Self::$variant => $code),+
                }
            }

            pub fn from_code(code: &str) -> Option<Self> {
                match code {
                    $($code => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

pub(crate) use coded;

#[cfg(test)]
mod tests {
    use crate::entity::employee_type::EmployeeType;
    use crate::entity::scheduling_method::SchedulingMethod;
    use crate::entity::projected_hours_reduction_method::ProjectedHoursReductionMethod;
    use crate::entity::employee_avail_type::EmployeeAvailType;
    use crate::entity::employee_pay_type::EmployeePayType;
    use crate::entity::employee_status_type::EmployeeStatusType;
    use crate::entity::planned_shift_sorting_method::PlannedShiftSortingMethod;
    use crate::entity::job_sort_order_type::JobSortOrderType;
    use crate::entity::schedule_mode::ScheduleMode;
    use std::collections::BTreeSet;

    const SCHEMA: &str = include_str!("../../schema/schema.xml");

    fn schema_codes(name: &str) -> BTreeSet<&'static str> {
        let start = format!("<enum name=\"{name}\">");
        let (_, rest) = SCHEMA.split_once(&start).expect("enum is defined in schema.xml");
        let (body, _) = rest.split_once("</enum>").expect("enum is closed");
        body.split("code=\"").skip(1).map(|part| part.split_once('"').unwrap().0).collect()
    }

    macro_rules! check {
        ($schema_name:literal, $ty:ident) => {
            let codes: BTreeSet<&str> = $ty::ALL.iter().map(|v| v.code()).collect();
            assert_eq!(codes, schema_codes($schema_name), "{}", $schema_name);
            for value in $ty::ALL {
                assert_eq!($ty::from_code(value.code()), Some(*value));
            }
            assert_eq!($ty::from_code("?"), None);
        };
    }

    #[test]
    fn codes_match_the_schema_definitions() {
        check!("EmployeeType", EmployeeType);
        check!("SchedulingMethod", SchedulingMethod);
        check!("ProjectedHoursReductionMethod", ProjectedHoursReductionMethod);
        check!("EmployeeAvailType", EmployeeAvailType);
        check!("EmployeePayType", EmployeePayType);
        check!("EmployeeStatusType", EmployeeStatusType);
        check!("PlannedShiftSortingMethod", PlannedShiftSortingMethod);
        check!("JobSortOrderType", JobSortOrderType);
        check!("ScheduleModeType", ScheduleMode);
    }
}
