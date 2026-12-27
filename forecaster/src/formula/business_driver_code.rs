//! `KBICode.java` — resolves `#code[day_offset]` syntax to a value. Not a `KBI` subtype; a
//! formula-engine helper, hence living in `formula/` rather than `business_driver/` (`DATA_MODEL.md` §3).

use super::context::FormulaContext;
use super::reader::FormulaReader;
use crate::business_driver::BusinessDriverValueType;
use crate::engine::ForecasterError;
use joda_rs::LocalDate;

#[derive(Debug, Clone, PartialEq)]
pub struct BusinessDriverCodeRef {
    pub business_driver_code: String,
    pub day_offset: i32,
}

/// `new KBICode(formulaReader, formula)`, called with the reader positioned just after the
/// leading `#` (the caller — `KBIFormula::parse` or a function's argument parser — consumes it).
pub fn parse_business_driver_code_ref(
    owner_business_driver_code: &str,
    reader: &mut FormulaReader,
) -> Result<BusinessDriverCodeRef, ForecasterError> {
    let business_driver_code = read_business_driver_code_text(owner_business_driver_code, reader)?;
    let day_offset = read_day_offset(owner_business_driver_code, reader)?;
    Ok(BusinessDriverCodeRef {
        business_driver_code,
        day_offset,
    })
}

fn read_business_driver_code_text(
    owner_business_driver_code: &str,
    reader: &mut FormulaReader,
) -> Result<String, ForecasterError> {
    let mut temp = String::new();
    let mut found_bracket = false;

    while reader.has_next() {
        let ch = reader.next();
        if ch == '[' {
            found_bracket = true;
            break;
        }
        temp.push(ch);
    }

    if !found_bracket {
        return Err(ForecasterError::BusinessDriverCompute {
            business_driver_code: owner_business_driver_code.to_string(),
            message: "Unable to locate the day offset bracket.".to_string(),
        });
    }

    Ok(temp)
}

fn read_day_offset(owner_business_driver_code: &str, reader: &mut FormulaReader) -> Result<i32, ForecasterError> {
    let mut temp = String::new();
    let mut found_bracket = false;

    while reader.has_next() {
        let ch = reader.next();
        if ch == ']' {
            found_bracket = true;
            break;
        }
        temp.push(ch);
    }

    if !found_bracket {
        return Err(ForecasterError::BusinessDriverCompute {
            business_driver_code: owner_business_driver_code.to_string(),
            message: "Unable to find the closing bracket for the day offset.".to_string(),
        });
    }

    temp.parse::<i32>().map_err(|_| ForecasterError::BusinessDriverCompute {
        business_driver_code: owner_business_driver_code.to_string(),
        message: format!("'{temp}' is not a valid day offset."),
    })
}

impl BusinessDriverCodeRef {
    /// `KBICode.calculate(date, kbiReaderWriter, valueType)`.
    pub fn evaluate(
        &self,
        owner_business_driver_code: &str,
        date: LocalDate,
        value_type: BusinessDriverValueType,
        ctx: &dyn FormulaContext,
    ) -> Result<f64, ForecasterError> {
        let business_driver_id = ctx.business_driver_id_for_code(&self.business_driver_code)?.ok_or_else(|| {
            ForecasterError::BusinessDriverCompute {
                business_driver_code: owner_business_driver_code.to_string(),
                message: format!(
                    "Unable to find the business driver {} in the database.",
                    self.business_driver_code
                ),
            }
        })?;

        let date_to_read = date.plus_days(self.day_offset as i64);

        ctx.read_business_driver_stat_value(business_driver_id, date_to_read, value_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_code_and_offset() {
        let mut reader = FormulaReader::new("ROOMS[-1]rest");
        let business_driver_code = parse_business_driver_code_ref("OWNER", &mut reader).unwrap();
        assert_eq!(business_driver_code.business_driver_code, "ROOMS");
        assert_eq!(business_driver_code.day_offset, -1);
        assert_eq!(reader.next(), 'r');
    }

    #[test]
    fn missing_bracket_is_an_error() {
        let mut reader = FormulaReader::new("ROOMS");
        assert!(parse_business_driver_code_ref("OWNER", &mut reader).is_err());
    }
}
