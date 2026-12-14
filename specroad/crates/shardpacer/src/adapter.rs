//! Adapter output. Scheduling never parses a tool's selection keys.
use crate::Result;
use crate::domain::{Finish, HostId, TestIdentity};

#[derive(Clone, Debug)]
pub struct SelectedTest {
    pub selector: String,
    pub identity: TestIdentity,
}
#[derive(Clone, Debug)]
pub struct ExecutionUnit {
    pub tests: Vec<SelectedTest>,
    pub eligible_hosts: Vec<HostId>,
    pub repeat_safe: bool,
    pub parallel_safe: bool,
}

pub trait TestAdapter {
    fn resolve(&self, selectors: &[String]) -> Result<Vec<ExecutionUnit>>;
    fn execute(
        &self,
        unit: &ExecutionUnit,
        report: &mut dyn FnMut(Finish) -> Result<()>,
    ) -> Result<()>;
    /// Revalidate the exact dispatch binding at the common execution boundary.
    fn execute_on(
        &self,
        host: &HostId,
        selectors: &[String],
        report: &mut dyn FnMut(Finish) -> Result<()>,
    ) -> Result<()> {
        let units = self.resolve(selectors)?;
        let [unit] = units.as_slice() else {
            return Err(crate::Error::Conflict(
                "bound selection must resolve to one execution unit".into(),
            ));
        };
        if !unit.eligible_hosts.contains(host) {
            return Err(crate::Error::Conflict("ineligible runner".into()));
        }
        if selectors.is_empty() || !unit.tests.iter().map(|t| &t.selector).eq(selectors.iter()) {
            return Err(crate::Error::Conflict(
                "bound adapter selection changed".into(),
            ));
        }
        self.execute(unit, report)
    }
}
