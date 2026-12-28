//! Resolves `KBIFormula`'s `computing` field — a mutable recursion guard on the (persistent,
//! reused-across-dates) formula object — into an explicit, threadable guard.
//!
//! Java's guard only ever matters at one re-entrancy point: `CalculatedKBI.computeValue()` calling
//! its own cached `KBIFormula.calculate()`, which can transitively (through a `#code` reference
//! resolved by `KBIList.getKBI`) reach back into the *same* business driver's `computeValue()` and its *same*
//! `KBIFormula` instance, forming a cycle. Nothing inside the pure formula AST/evaluator in this
//! module re-enters a business driver's own computation by itself (`KBICode`/`Function` only read already
//! materialized stat values through `FormulaContext`, never call back into `BusinessDriver::compute_value`) —
//! so `FormulaGuard` is defined here, ready to be threaded through `BusinessDriver::compute_value` once that
//! method exists (Phase 2), rather than wired into `evaluate()` prematurely.

use crate::engine::ForecasterError;
use ids::BusinessDriverId;

#[derive(Debug, Default)]
pub struct FormulaGuard {
    computing: Vec<BusinessDriverId>,
}

impl FormulaGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// `if (computing) throw new KBIComputeException(kbi.getCode(), "Recursive Error");` followed
    /// by `computing = true`, combined into one call. `business_driver_code` is the business driver whose formula is being
    /// entered, used both as the cycle key and as the error's business-driver-code context.
    pub fn try_enter(&mut self, business_driver_id: BusinessDriverId, business_driver_code: &str) -> Result<(), ForecasterError> {
        if self.computing.contains(&business_driver_id) {
            return Err(ForecasterError::BusinessDriverCompute {
                business_driver_code: business_driver_code.to_string(),
                message: "Recursive Error".to_string(),
            });
        }
        self.computing.push(business_driver_id);
        Ok(())
    }

    /// `computing = false`.
    pub fn leave(&mut self, business_driver_id: BusinessDriverId) {
        if let Some(pos) = self.computing.iter().position(|&id| id == business_driver_id) {
            self.computing.remove(pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_direct_recursion() {
        let mut guard = FormulaGuard::new();
        let business_driver = BusinessDriverId::from_u128(1);
        guard.try_enter(business_driver, "ROOMS").unwrap();
        let err = guard.try_enter(business_driver, "ROOMS").unwrap_err();
        assert_eq!(
            err,
            ForecasterError::BusinessDriverCompute {
                business_driver_code: "ROOMS".to_string(),
                message: "Recursive Error".to_string(),
            }
        );
    }

    #[test]
    fn leaving_allows_re_entry() {
        let mut guard = FormulaGuard::new();
        let business_driver = BusinessDriverId::from_u128(1);
        guard.try_enter(business_driver, "ROOMS").unwrap();
        guard.leave(business_driver);
        assert!(guard.try_enter(business_driver, "ROOMS").is_ok());
    }

    #[test]
    fn unrelated_business_drivers_do_not_collide() {
        let mut guard = FormulaGuard::new();
        guard.try_enter(BusinessDriverId::from_u128(1), "ROOMS").unwrap();
        assert!(guard.try_enter(BusinessDriverId::from_u128(2), "ARRIVALS").is_ok());
    }
}
