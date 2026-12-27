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
    use crate::workcontent::domain::standard_type::StandardType;
    use crate::workcontent::domain::recurring_task_standard::FrequencyType;
    use crate::workcontent::domain::recurring_task_standard::MonthlyIntervalType;
    use crate::workcontent::domain::recurring_task_standard::DurationType;
    use crate::workcontent::domain::shift_source::ShiftSource;
    use crate::workcontent::domain::units::Units;
    use crate::workcontent::domain::salary_mode::SalaryMode;
    use crate::workcontent::domain::non_flowed_distribution_method::NonFlowedDistributionMethod;
    use crate::workcontent::domain::distribution_method::DistributionMethod;
    use crate::workcontent::domain::plan_type::PlanType;
    use crate::workcontent::domain::spread_standard::SpreadStandardType;
    use crate::workcontent::domain::work_type::WorkType;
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
        check!("StandardTypeEnum", StandardType);
        check!("FrequencyTypeEnum", FrequencyType);
        check!("MonthlyIntervalEnum", MonthlyIntervalType);
        check!("DurationTypeEnum", DurationType);
        check!("ShiftSourceType", ShiftSource);
        check!("UnitsEnum", Units);
        check!("SalaryModeEnum", SalaryMode);
        check!("NonFlowedDistributionMethodEnum", NonFlowedDistributionMethod);
        check!("DistributionMethodEnum", DistributionMethod);
        check!("PlanType", PlanType);
        check!("SpreadStandardTypeEnum", SpreadStandardType);
        check!("WorkTypeEnum", WorkType);
    }
}
