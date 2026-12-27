#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonFlowedDistributionMethod {
    BEGINNING,
    MIDDLE,
    END,
    EVEN,
    VARYING
}

crate::coded::coded!(NonFlowedDistributionMethod {
    BEGINNING => "B",
    MIDDLE => "M",
    END => "E",
    EVEN => "V",
    VARYING => "Y",
});
