#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftSource {
    Auto,
    Manual,
    Rule
}

crate::coded::coded!(ShiftSource {
    Auto => "A",
    Manual => "M",
    Rule => "R",
});
