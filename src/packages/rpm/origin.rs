//! Pattern: Adapter - what `rpm` says of where an installed package came from, read into the [`Origin`] of the contract.
//!
//! The signature claims come from the header of the installed package (`rpm -q`, `%{OPENPGP:pgpsig}`, an array: one value per
//! signature; before rpm 6 `%{RSAHEADER:pgpsig}` and `%{DSAHEADER:pgpsig}`). The header id is an UNVERIFIED claim: a package installed
//! with the signature check off can carry any id. It only selects which packages may be OFFERED an update; the update's own signed
//! fetch and verify stays the security. The repository (`dnf repoquery --installed`, `from_repo`) is a hint a person can edit and
//! never decides; it is NOT asked here: one `dnf` start per package (about 0.3 s each) made a listing of 34 packages take 9 s, and no
//! consumer uses it, so `repo` is always `None` in the answer.
//!
//! ONE `rpm -q` call names every package (`-- a b c`), a second one only for the packages the first one found no claim for (rpm 4
//! tags): the number of processes is constant, never one per package. Every question: no shell, the exact names after `--`,
//! `LC_ALL=C` (the commander sets it; rpm translates "Key ID"), bounded output. What does not parse exactly is [`Origin::Unknown`],
//! never a guess.

use fs_core_value::CheckedName as _;
use fs_core_value::PackageName;
use fs_os_contract::{Fingerprint, KeyId, Origin, OsRefusal, SignatureClaim};

use crate::packages::rpm::object::Rpm;

/// More than this many bytes of an answer PER NAME is not read (a signature line is about 100 bytes).
const BOUND: usize = 16 * 1024;
/// rpm 6 and later: one line per signature, an instance starts with `@name`.
const SIGNATURES: &str = "@%{NAME}\\n[%{OPENPGP:pgpsig}\\n]";
/// rpm 4: the two header signatures of an instance.
const SIGNATURES_OLD: &str = "@%{NAME}\\n%{RSAHEADER:pgpsig}\\n%{DSAHEADER:pgpsig}\\n";

/// The edge normaliser of what `rpm` or `gpg` print: no white space, no `:` between groups, lower case. The contract types
/// parse STRICTLY (lower-case digits only), so the reading of text is where a printed form is made plain; private, no API.
fn plain_digits(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != ':')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The claim a single line of `pgpsig` makes: the last comma-separated part must be exactly `Key ID <16 hex>` or
/// `Key fingerprint <hex>`. Text of another language, or anything else, claims nothing.
fn line_claim(line: &str) -> Option<SignatureClaim> {
    let last = line.rsplit(", ").next()?;
    if let Some(id) = last.strip_prefix("Key ID ") {
        return KeyId::parse(&plain_digits(id)).map(SignatureClaim::KeyId);
    }
    let full = last.strip_prefix("Key fingerprint ")?;
    Fingerprint::parse(&plain_digits(full)).map(SignatureClaim::Fingerprint)
}

/// What one answer says of one name.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Said {
    /// The claims all instances agree on (at least one).
    Claims(Vec<SignatureClaim>),
    /// The answer cannot be trusted (instances that disagree, another name, over the bound): final, no second try.
    Untrusted,
    /// Nothing is said of this name, or no claim: the older tags may still say.
    Nothing,
}

/// The instances of `out`, each with the name it starts with and its claims; `None` for text before the first instance.
fn instances(out: &str) -> Option<Vec<(&str, Vec<SignatureClaim>)>> {
    let mut found: Vec<(&str, Vec<SignatureClaim>)> = Vec::new();
    for line in out.lines() {
        if let Some(named) = line.strip_prefix('@') {
            found.push((named, Vec::new()));
        } else {
            found.last_mut()?.1.extend(line_claim(line));
        }
    }
    Some(found)
}

/// What `out` says of each of `names`, in order. An answer over the bound, with text before the first instance or with an instance
/// of a name nobody asked for cannot be trusted as a whole.
pub(crate) fn read(out: &str, names: &[PackageName]) -> Vec<Said> {
    let untrusted = || names.iter().map(|_| Said::Untrusted).collect();
    if out.len() > BOUND * names.len().max(1) {
        return untrusted();
    }
    let Some(all) = instances(out) else {
        return untrusted();
    };
    if all
        .iter()
        .any(|(named, _)| !names.iter().any(|n| n.as_str() == *named))
    {
        return untrusted();
    }
    names
        .iter()
        .map(|name| {
            let mut same: Option<Vec<SignatureClaim>> = None;
            for (_, found) in all.iter().filter(|(named, _)| *named == name.as_str()) {
                let mut found = found.clone();
                found.sort_by_key(|claim| format!("{claim:?}"));
                found.dedup();
                match &same {
                    Some(before) if *before != found => return Said::Untrusted,
                    _ => same = Some(found),
                }
            }
            match same {
                Some(claims) if !claims.is_empty() => Said::Claims(claims),
                _ => Said::Nothing,
            }
        })
        .collect()
}

/// The claims of every instance in `out`, or `None` when the answer cannot be trusted as a whole or names no claim at all.
#[cfg(test)]
fn claims(out: &str, name: &PackageName) -> Option<Vec<SignatureClaim>> {
    match read(out, std::slice::from_ref(name)).remove(0) {
        Said::Claims(found) => Some(found),
        Said::Untrusted | Said::Nothing => None,
    }
}

impl Rpm {
    /// One `rpm` call for the claims of all `names` in `format`: what an answer that ended 0 says; any other end says nothing.
    fn signatures(&self, format: &str, names: &[&PackageName]) -> Result<Vec<Said>, OsRefusal> {
        let wanted: Vec<PackageName> = names.iter().map(|n| (*n).clone()).collect();
        let mut args = vec!["-q", "--qf", format, "--"];
        args.extend(wanted.iter().map(PackageName::as_str));
        let ended = self.ask(&args)?;
        if ended.code != Some(0) {
            return Ok(wanted.iter().map(|_| Said::Nothing).collect());
        }
        Ok(read(&ended.out, &wanted))
    }

    /// Where the installed packages `names` came from, one answer per name, in order, in at most TWO `rpm` calls however many names
    /// there are. The rpm 4 tags are asked (once, for the names that need it) when the rpm 6 question fails (the tag is unknown, exit
    /// code not 0) OR names no claim for a package (one signed by an older `rpmsign` has no such line, while `RSAHEADER` carries the
    /// id). An answer that cannot be trusted is final: no second try. What cannot be read is [`Origin::Unknown`]; a system that
    /// cannot be asked is an error for every name.
    pub(crate) fn origins(&self, names: &[&PackageName]) -> Vec<Result<Origin, OsRefusal>> {
        if names.is_empty() {
            return Vec::new();
        }
        let mut said = match self.signatures(SIGNATURES, names) {
            Ok(said) => said,
            Err(refused) => return names.iter().map(|_| Err(refused.clone())).collect(),
        };
        let again: Vec<usize> = (0..said.len())
            .filter(|i| said[*i] == Said::Nothing)
            .collect();
        if !again.is_empty() {
            let asked: Vec<&PackageName> = again.iter().map(|i| names[*i]).collect();
            match self.signatures(SIGNATURES_OLD, &asked) {
                Ok(second) => {
                    for (i, found) in again.into_iter().zip(second) {
                        said[i] = found;
                    }
                }
                Err(refused) => {
                    return names.iter().map(|_| Err(refused.clone())).collect();
                }
            }
        }
        said.into_iter()
            .map(|found| match found {
                Said::Claims(signatures) => Ok(Origin::Known {
                    signatures,
                    repo: None,
                }),
                Said::Untrusted | Said::Nothing => Ok(Origin::Unknown),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name() -> PackageName {
        PackageName::parse("tasks").unwrap()
    }

    const ID: &str = "RSA/SHA256, Thu Jul 16 01:19:54 2026, Key ID 655a4b02f577861e";
    const FULL: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    fn id(text: &str) -> SignatureClaim {
        SignatureClaim::KeyId(KeyId::parse(text).unwrap())
    }

    #[test]
    fn a_key_id_and_a_fingerprint_are_read_from_the_last_part_only() {
        assert_eq!(
            claims(&format!("@tasks\n{ID}\n"), &name()),
            Some(vec![id("655a4b02f577861e")])
        );
        let v6 =
            format!("@tasks\nEdDSA/SHA512, Wed Dec 23 03:43:47 2026, Key fingerprint {FULL}\n");
        let full = SignatureClaim::Fingerprint(Fingerprint::parse(FULL).unwrap());
        assert_eq!(claims(&v6, &name()), Some(vec![full]));
        // upper-case hex is the same id
        let upper = "@tasks\nRSA/SHA256, Thu Jul 16 01:19:54 2026, Key ID 655A4B02F577861E\n";
        assert_eq!(claims(upper, &name()), Some(vec![id("655a4b02f577861e")]));
    }

    #[test]
    fn several_signatures_are_all_read() {
        let out = format!(
            "@tasks\n{ID}\nEdDSA/SHA512, Wed Dec 23 03:43:47 2026, Key fingerprint {FULL}\n"
        );
        assert_eq!(claims(&out, &name()).map(|c| c.len()), Some(2));
    }

    #[test]
    fn instances_that_agree_are_one_answer_and_instances_that_differ_are_unknown() {
        let same = format!("@tasks\n{ID}\n@tasks\n{ID}\n");
        assert_eq!(claims(&same, &name()), Some(vec![id("655a4b02f577861e")]));
        let other = "RSA/SHA256, Thu Jul 16 01:19:54 2026, Key ID 2134001a0c2f46c8";
        assert_eq!(
            claims(&format!("@tasks\n{ID}\n@tasks\n{other}\n"), &name()),
            None
        );
        // one instance signed, the other not
        assert_eq!(claims(&format!("@tasks\n{ID}\n@tasks\n"), &name()), None);
        // an instance of another name
        assert_eq!(
            claims(&format!("@tasks\n{ID}\n@taskz\n{ID}\n"), &name()),
            None
        );
    }

    #[test]
    fn what_does_not_parse_exactly_claims_nothing() {
        for out in [
            "",
            "@tasks\n",
            "@tasks\n(none)\n",
            "@tasks\nRSA/SHA256, Thu Jul 16 01:19:54 2026, Key ID 655a4b02f57786\n",
            "@tasks\nRSA/SHA256, Thu Jul 16 01:19:54 2026, Key ID 655a4b02f577861e extra\n",
            "@tasks\nRSA/SHA256, Do Jul 16 01:19:54 2026, Schluessel-ID 655a4b02f577861e\n",
            "@tasks\nKey ID 655a4b02f577861g\n",
            "@tasks\nRSA/SHA256, Key ID 655a4b02f577861e, Key fingerprint abc\n",
            "655a4b02f577861e\n",
            "Key ID 655a4b02f577861e\n@tasks\n",
            "@other\nRSA/SHA256, Thu Jul 16 01:19:54 2026, Key ID 655a4b02f577861e\n",
        ] {
            assert_eq!(claims(out, &name()), None, "{out:?}");
        }
    }

    #[test]
    fn an_answer_over_the_bound_is_not_read() {
        let long = format!("@tasks\n{ID}\n{}", "x\n".repeat(BOUND));
        assert_eq!(claims(&long, &name()), None);
    }

    #[test]
    fn a_gpg_printed_claim_parses_after_the_edge_normaliser_and_the_kernel_parse_refuses_it_raw() {
        let printed = "00112233 44556677 8899AABB CCDDEEFF 00112233 44556677 8899AABB CCDDEEFF";
        assert!(Fingerprint::parse(printed).is_none());
        assert!(Fingerprint::parse(&printed.to_ascii_lowercase()).is_none());
        let line = format!("EdDSA/SHA512, Wed Dec 23 03:43:47 2026, Key fingerprint {printed}");
        let full = Fingerprint::parse(FULL).unwrap();
        assert_eq!(line_claim(&line), Some(SignatureClaim::Fingerprint(full)));
        assert_eq!(plain_digits("AB:cd 12"), "abcd12");
    }
}
