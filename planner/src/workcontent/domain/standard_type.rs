/// `StandardType`. Java calls `BASIC` `SIMPLE_NON_FLOWED` and `ADVANCED` `KBI_RELATED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardType {
    NONE,
    BASIC,
    ADVANCED,
    SALARIED,
    /// Not planned yet: see `GenerationError::EventRelatedNotSupported`.
    #[allow(non_camel_case_types)] EVENT_RELATED,
}

crate::coded::coded!(StandardType {
    NONE => "N",
    BASIC => "H",
    ADVANCED => "K",
    SALARIED => "S",
    EVENT_RELATED => "E",
});
