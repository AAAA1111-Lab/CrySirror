//! Shared strict StringComparer dispatch; culture and ordinal profiles use one contract.
use super::*;
impl Runtime {
    pub(crate) fn ordinal_string_comparer_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        self.globalization_call(e, args)
    }
}
