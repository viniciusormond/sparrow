use jagua_rs::probs::spp::entities::{SPInstance, SPSolution};

/// Trait for listeners that can receive solutions during the optimization process
pub trait SolutionListener {
    fn report(&mut self, report: ReportType, solution: &SPSolution, instance: &SPInstance);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportType {
    /// Report contains a feasible solution reached by the exploration phase.
    ExplFeas,
    /// Report contains an infeasible solution reached by the exploration phase.
    ExplInfeas,
    /// Report contains an intermediate solution from the exploration phase that is closer to feasibility than the previous one.
    ExplImproving,
    /// Report contains a feasible solution from the comparison phase.
    CmprFeas,
    /// Report contains the final solution
    Final
}

/// Trait for listeners that can receive solutions from multi-bin optimization
pub trait MultiBinSolutionListener: SolutionListener {
    /// Sets the current bin index for routing report() calls to report_bin()
    fn set_current_bin(&mut self, bin_idx: usize);

    /// Report a solution for a specific bin
    fn report_bin(&mut self, bin_idx: usize, report: ReportType, solution: &SPSolution, instance: &SPInstance);
}

/// A dummy implementation of the `SolutionListener` trait that does nothing.
pub struct DummySolListener;

impl SolutionListener for DummySolListener {
    fn report(&mut self, _report: ReportType, _solution: &SPSolution, _instance: &SPInstance) {
        // Do nothing
    }
}
