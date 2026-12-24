//! The format of a dnf repo file: sections, keys, values as text. A bad line is a notice and the rest still reads.
//!
//! Pattern: Specification (the INI of `/etc/yum.repos.d/*.repo`).

use super::facts::{DnfRepo, DnfSources, Ignored, Notice, SECRET_KEYS, SourceUrl, UrlKind};
use super::redact::{has_schemeless_userinfo, is_gap, redacted_words, url_value_is_unsafe};

fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
}

fn flag(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn words(value: &str) -> impl Iterator<Item = String> + '_ {
    value
        .split(is_gap)
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
}

/// The text of one file: sections `[id]` and `key=value` lines; a line that starts with white space continues the value above it (dnf's
/// lists). Nothing is evaluated.
pub(super) fn parse(file: &str, text: &str, found: &mut DnfSources) {
    let mut current: Option<(DnfRepo, Option<(String, String)>)> = None;
    let mut skipping = false;
    let flush = |current: &mut Option<(DnfRepo, Option<(String, String)>)>,
                 found: &mut DnfSources| {
        if let Some((mut repo, last)) = current.take() {
            if let Some((key, value)) = last {
                apply(&mut repo, &key, &value);
            }
            if found.repos.iter().any(|r| r.id == repo.id) {
                found.notices.push(Notice {
                    file: file.to_owned(),
                    why: Ignored::DuplicateSection,
                });
            } else {
                found.repos.push(repo);
            }
        }
    };
    for raw in text.lines() {
        if raw.chars().any(|c| c.is_control() && c != '\t') {
            found.notices.push(Notice {
                file: file.to_owned(),
                why: Ignored::BadLine,
            });
            continue;
        }
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            flush(&mut current, found);
            if is_plain_id(inner) {
                skipping = false;
                current = Some((
                    DnfRepo {
                        file: file.to_owned(),
                        id: inner.to_owned(),
                        enabled: true,
                        ..DnfRepo::default()
                    },
                    None,
                ));
            } else {
                skipping = true;
                found.notices.push(Notice {
                    file: file.to_owned(),
                    why: Ignored::BadSectionName,
                });
            }
            continue;
        }
        if skipping {
            continue;
        }
        let Some((repo, last)) = current.as_mut() else {
            found.notices.push(Notice {
                file: file.to_owned(),
                why: Ignored::BadLine,
            });
            continue;
        };
        if raw.starts_with([' ', '\t']) {
            // a continuation of the value above
            if let Some((_, value)) = last.as_mut() {
                value.push(' ');
                value.push_str(line);
                continue;
            }
        }
        let Some((key, value)) = line.split_once('=') else {
            found.notices.push(Notice {
                file: file.to_owned(),
                why: Ignored::BadLine,
            });
            continue;
        };
        if let Some((k, v)) = last.take() {
            apply(repo, &k, &v);
        }
        *last = Some((key.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    flush(&mut current, found);
}

fn apply(repo: &mut DnfRepo, key: &str, value: &str) {
    match key {
        "name" => repo.name = Some(value.to_owned()),
        "baseurl" | "metalink" | "mirrorlist" => {
            let kind = match key {
                "baseurl" => UrlKind::Base,
                "metalink" => UrlKind::Metalink,
                _ => UrlKind::Mirrorlist,
            };
            if url_value_is_unsafe(value) {
                // Fail closed (A3 M2, A4 K7): a `,` is legal in userinfo, so a password can be cut into two words; nothing of the value
                // is held, only that it carried a credential.
                repo.has_credentials = true;
                repo.urls.push(SourceUrl {
                    kind,
                    text: "[redacted]".to_owned(),
                });
            } else {
                repo.urls
                    .extend(words(value).map(|text| SourceUrl { kind, text }));
            }
        }
        "enabled" => repo.enabled = flag(value).unwrap_or(false),
        "gpgcheck" => repo.signature_check = Some(flag(value).unwrap_or(false)),
        "repo_gpgcheck" => repo.metadata_signature_check = Some(flag(value).unwrap_or(false)),
        "gpgkey" => repo.keys.extend(words(value)),
        _ if SECRET_KEYS.contains(&key) => repo.has_credentials = true,
        _ => {
            // Any other key may carry a `scheme://user:pass@host` value (`proxy=`): it is held redacted and the repo is marked (A4 M2).
            let mut clean = redacted_words(value);
            // Fail closed (K5 of A4): a `,` is legal in userinfo, so a url can be split inside its password; when a `://` value still has an
            // `@` after the redaction nothing of it is held.
            if (clean.contains("://") && clean.contains('@')) || has_schemeless_userinfo(&clean) {
                "[redacted]".clone_into(&mut clean);
            }
            if clean != value {
                repo.has_credentials = true;
            }
            repo.other.push((key.to_owned(), clean));
        }
    }
}
