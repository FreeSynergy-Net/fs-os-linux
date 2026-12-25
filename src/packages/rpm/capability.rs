//! Pattern: Value Object - what `rpm` calls a capability (a name a package provides or requires) and one line of
//! `rpm -qp --requires`, read ONCE at the edge into objects (parse, don't validate).

/// A capability name: `fs-module-tasks`, `/bin/sh`, `libc.so.6()(64bit)`. Never empty, never with white space, never
/// starting with `-` (it is handed to `rpm` as an operand, and must not be read as an option).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Capability(String);

impl Capability {
    /// `None` for text that cannot be one capability.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let usable = !text.is_empty()
            && !text.starts_with('-')
            && !text.starts_with('(')
            && !text.chars().any(|c| c.is_whitespace() || c.is_control());
        usable.then(|| Self(text.to_owned()))
    }

    /// The name as `rpm` writes it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How a requirement compares versions (`rpm` writes `<`, `<=`, `=`, `>=`, `>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `=`
    Equal,
    /// `>=`
    GreaterOrEqual,
    /// `>`
    Greater,
}

impl Relation {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "<" => Self::Less,
            "<=" => Self::LessOrEqual,
            "=" => Self::Equal,
            ">=" => Self::GreaterOrEqual,
            ">" => Self::Greater,
            _ => return None,
        })
    }
}

/// The version of a requirement as the package wrote it (`1:2.0-1`; an epoch and a release are not a `Version`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredVersion(String);

impl RequiredVersion {
    /// The text as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A "rich" dependency, `(a if b)`: kept whole, never taken apart here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expression(String);

impl Expression {
    /// The text as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One line of `rpm -qp --requires`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Requirement {
    /// A capability, with the version it compares, if any.
    Plain(Capability, Option<(Relation, RequiredVersion)>),
    /// A rich dependency.
    Rich(Expression),
}

impl Requirement {
    /// Reads one line; `None` when it has a shape `rpm` does not write.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let line = line.trim();
        if line.starts_with('(') {
            return Some(Self::Rich(Expression(line.to_owned())));
        }
        let mut words = line.split_whitespace();
        let capability = Capability::parse(words.next()?)?;
        let compared = match (words.next(), words.next(), words.next()) {
            (None, _, _) => None,
            (Some(op), Some(version), None) => {
                Some((Relation::parse(op)?, RequiredVersion(version.to_owned())))
            }
            _ => return None,
        };
        Some(Self::Plain(capability, compared))
    }

    /// The capability of a plain requirement.
    #[must_use]
    pub fn capability(&self) -> Option<&Capability> {
        match self {
            Self::Plain(capability, _) => Some(capability),
            Self::Rich(_) => None,
        }
    }
}

/// Whether the system has a package that provides a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provision {
    /// An installed package provides it.
    Provided,
    /// None does (`rpm` said so in its own words).
    Missing,
}
