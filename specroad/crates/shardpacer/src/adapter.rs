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
}
