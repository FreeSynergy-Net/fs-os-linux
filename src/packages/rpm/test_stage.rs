//! Pattern: Test Double - checked bytes for the tests: the stage entry of the kit of `fs_core_os`, measured for exactly these bytes.
use fs_core_os::kit;
use fs_core_os::{Order, Staged};
use fs_core_value::{PackageName, Version};

/// The bytes of a pretended package are `name|version`; the stage entry is for exactly these bytes.
pub(crate) fn staged(text: &str) -> Staged {
    kit::staged(text.as_bytes())
}

/// The order for `name` at 1.0.0 over `staged`.
pub(crate) fn order<'a>(name: &'a PackageName, staged: &'a Staged) -> Order<'a> {
    Order::new(name, Version::new(1, 0, 0), staged, "")
}
