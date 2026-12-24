//! Redaction of credentials in values: a `user:pass@` of a url is cut, a value that cannot be cut cleanly is held whole as `[redacted]`.
//!
//! Pattern: Fail closed (a password may contain a comma, so a split can cut it in two: nothing of such a value is kept).

/// A word with `user:pass@` and no scheme (`proxy=u:p@host:3128`): the part before the `@` has a `:` and no `/`.
pub(super) fn has_schemeless_userinfo(value: &str) -> bool {
    value.split(is_gap).any(|word| {
        !word.contains("://")
            && word
                .split_once('@')
                .is_some_and(|(before, _)| before.contains(':') && !before.contains('/'))
    })
}

/// A url value that cannot be cut cleanly: after the per-word redaction an `@` is left, or a word with an `@` has no scheme.
pub(super) fn url_value_is_unsafe(value: &str) -> bool {
    value.contains('@')
        && (redacted_words(value).contains('@')
            || value
                .split(is_gap)
                .any(|word| word.contains('@') && !word.contains("://")))
}

/// White space and a comma separate the words of a value (the same as `words`).
pub(super) fn is_gap(c: char) -> bool {
    c.is_whitespace() || c == ','
}

/// A value with every word that has a `user:pass@` in its authority redacted; a value without one is returned as it was.
pub(super) fn redacted_words(value: &str) -> String {
    if !value.contains('@') {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while !rest.is_empty() {
        let end = rest.find(is_gap).unwrap_or(rest.len());
        out.push_str(&redacted(&rest[..end]));
        let gap = rest[end..]
            .find(|c: char| !is_gap(c))
            .map_or(rest.len(), |at| end + at);
        out.push_str(&rest[end..gap]);
        rest = &rest[gap..];
    }
    out
}

/// `scheme://user:pass@host/...` -> `scheme://host/...` for any text with a `://` followed by an `@` before the first `/`.
pub(super) fn redacted(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let authority_end = rest.find('/').unwrap_or(rest.len());
        if let Some(at) = rest[..authority_end].rfind('@') {
            return format!("{scheme}://{}", &rest[at + 1..]);
        }
    }
    url.to_owned()
}
