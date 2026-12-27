#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanType {
    Forecast,
    Generated,
    Original,
    Standard
}

crate::coded::coded!(PlanType {
    Forecast => "F",
    Generated => "G",
    Original => "O",
    Standard => "S",
});
