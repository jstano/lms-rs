//! Port of `com.unifocus.watson.common.enums.Rounded`.
//!
//! Which way a punch was rounded. No Java rounding rule sets it: punch creators
//! write `NONE`, and the out-punch correction rule copies it from the in punch.
//! Like `PunchType`, the codes are shared with the UFTC time clock.

use crate::coded_enum;

coded_enum! {
    /// A punch's rounding direction. `Rounded`.
    Rounded {
        /// Rounded down.
        Down => "D",
        /// Not rounded. Java's `NONE`.
        NotRounded => "N",
        /// Rounded up.
        Up => "U",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_round_trips() {
        for value in Rounded::VALUES {
            assert_eq!(Rounded::from_code(value.code()), Some(*value));
        }
    }

    #[test]
    fn the_codes_match_the_schema() {
        assert_eq!(Rounded::Down.code(), "D");
        assert_eq!(Rounded::NotRounded.code(), "N");
        assert_eq!(Rounded::Up.code(), "U");
    }
}
