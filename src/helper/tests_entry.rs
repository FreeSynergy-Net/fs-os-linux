//! Rows of the entry of the helper program: the only argument, the person from the prompt and the whole run through a loader.
//!
//! Pattern: Table of rows over a Test Double (a loader that answers scripted bytes).

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::time::Duration;

use fs_core_os::PlanId;
use fs_core_time::{BootId, Ticks};

use super::tests::{REMOVE, me, plan_text, private_folder};
use super::{
    LoadedPlan, Places, PlanLoader, Reason, Runner, enter, person_from_env, plan_id_from_args,
};

fn os(texts: &[&str]) -> Vec<OsString> {
    texts.iter().map(OsString::from).collect()
}

#[test]
fn only_one_plan_id_of_64_lower_case_hex_digits_is_an_argument() {
    let good = "ab".repeat(32);
    assert!(plan_id_from_args(&os(&["helper", &good])).is_ok());
    for bad in [
        os(&["helper"]),
        os(&["helper", &good, "extra"]),
        os(&["helper", "--help"]),
        os(&["helper", "/etc/passwd"]),
        os(&["helper", &good.to_uppercase()]),
        os(&["helper", &"ab".repeat(31)]),
        os(&["helper", ""]),
    ] {
        assert_eq!(plan_id_from_args(&bad), Err(Reason::BadPlan), "{bad:?}");
    }
}

#[test]
fn the_person_is_plain_decimal_digits_and_never_root() {
    assert_eq!(person_from_env(Some(OsStr::new("1000"))), Ok(1000));
    for bad in [
        None,
        Some(""),
        Some("0"),
        Some("-1"),
        Some("1e3"),
        Some(" 1000"),
        Some("+5"),
        Some("4294967296"),
        Some("root"),
    ] {
        assert_eq!(
            person_from_env(bad.map(OsStr::new)),
            Err(Reason::BadPlan),
            "{bad:?}"
        );
    }
}

/// Answers the scripted bytes whatever id is asked, and remembers which person it was asked for.
struct Scripted {
    bytes: Vec<u8>,
    asked_for: RefCell<Option<u32>>,
}

impl PlanLoader for Scripted {
    fn load(&self, _id: &PlanId, person: u32) -> Result<LoadedPlan, Reason> {
        *self.asked_for.borrow_mut() = Some(person);
        Ok(LoadedPlan {
            bytes: self.bytes.clone(),
        })
    }
}

struct Never;

impl Runner for Never {
    fn run(&self, _line: &[OsString]) -> Result<bool, Reason> {
        Ok(true)
    }
    fn query(&self, _line: &[OsString]) -> Result<Vec<u8>, Reason> {
        Err(Reason::Io)
    }
}

#[test]
fn the_loader_is_asked_for_the_person_of_the_prompt_and_the_bytes_are_checked_against_the_id_again()
{
    let scratch = tempfile::tempdir().expect("scratch");
    let places = Places {
        ledger: private_folder(scratch.path(), "ledger"),
        installed: private_folder(scratch.path(), "installed"),
        copies: private_folder(scratch.path(), "copies"),
        staging: private_folder(scratch.path(), "staging"),
        person: 0,
        root: me(),
    };
    crate::helper::Installed::open(&places.installed, places.root)
        .expect("folder")
        .record(&fs_core_value::CheckedName::parse("nano").expect("name"))
        .expect("record");
    let text = plan_text(600, REMOVE);
    let id = PlanId::of_plan(text.as_bytes()).to_hex();
    let boot = BootId::parse("boot1").expect("boot");
    let now = Ticks::since_boot(Duration::from_secs(10));
    let person_text = me().to_string();
    let loader = Scripted {
        bytes: text.clone().into_bytes(),
        asked_for: RefCell::default(),
    };
    enter(
        &os(&["helper", &id]),
        Some(OsStr::new(&person_text)),
        &loader,
        &boot,
        now,
        &places,
        &Never,
    )
    .expect("a run");
    assert_eq!(*loader.asked_for.borrow(), Some(me()));
    // a loader that hands over bytes of ANOTHER plan is caught by the id check
    let other = Scripted {
        bytes: format!("{text} ").into_bytes(),
        asked_for: RefCell::default(),
    };
    assert_eq!(
        enter(
            &os(&["helper", &id]),
            Some(OsStr::new(&person_text)),
            &other,
            &boot,
            now,
            &places,
            &Never
        ),
        Err(Reason::IdDiffers)
    );
}
