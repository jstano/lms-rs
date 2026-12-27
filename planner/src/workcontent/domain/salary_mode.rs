#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SalaryMode {
    WEEKLY,
    MONTHLY
}

crate::coded::coded!(SalaryMode {
    WEEKLY => "W",
    MONTHLY => "M",
});
