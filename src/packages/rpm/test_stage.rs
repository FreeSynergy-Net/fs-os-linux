//! Pattern: Test Double - checked bytes for the tests: the stage entry of the contract kit, for exactly these bytes.
use fs_core_value::{PackageName, Version};
use fs_os_contract::{Order, Staged};

/// The bytes of a pretended package are `name|version`; the stage entry is for exactly these bytes.
pub(crate) fn staged(text: &str) -> Staged {
    fs_os_contract::kit::staged(text.as_bytes())
}

/// The order for `name` at 1.0.0 over `staged`.
pub(crate) fn order<'a>(name: &'a PackageName, staged: &'a Staged) -> Order<'a> {
    Order::new(name, Version::new(1, 0, 0), staged, "")
}
