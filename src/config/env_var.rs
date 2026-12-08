//! Thin helpers over `std::env`. Parsing uses each type's own `FromStr`.

use super::ConfigError;
use secrecy::SecretString;
use std::{env, fmt::Display, ops::RangeInclusive, str::FromStr};

/// Required, non-empty, trimmed (protects against CRLF files and stray spaces).
pub(super) fn string(var: &'static str) -> Result<String, ConfigError> {
    let raw = raw(var)?;
    let value = raw.trim();
    if value.is_empty() {
        return Err(ConfigError::Empty { var });
    }
    Ok(value.to_owned())
}

/// Required secret with a minimum byte length. The value never appears in errors.
pub(super) fn secret(var: &'static str, min_bytes: usize) -> Result<SecretString, ConfigError> {
    let value = string(var)?;
    if value.len() < min_bytes {
        return Err(ConfigError::Invalid {
            var,
            reason: format!("must be at least {min_bytes} bytes, got {}", value.len()),
        });
    }
    Ok(SecretString::from(value))
}

/// Required value parsed with the type's own `FromStr`.
/// Use only for NON-secret variables: the raw value is included in the error.
pub(super) fn parse<T>(var: &'static str) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: Display,
{
    let value = string(var)?;
    value.parse::<T>().map_err(|e| ConfigError::Invalid {
        var,
        reason: format!("{e} (got {value:?})"),
    })
}

pub(super) fn check_range<T>(
    var: &'static str,
    value: T,
    range: RangeInclusive<T>,
) -> Result<T, ConfigError>
where
    T: PartialOrd + Display,
{
    if range.contains(&value) {
        Ok(value)
    } else {
        Err(ConfigError::Invalid {
            var,
            reason: format!(
                "{value} is outside the allowed range {}..={}",
                range.start(),
                range.end()
            ),
        })
    }
}

fn raw(var: &'static str) -> Result<String, ConfigError> {
    env::var(var).map_err(|e| match e {
        env::VarError::NotPresent => ConfigError::Missing { var },
        env::VarError::NotUnicode(_) => ConfigError::Invalid {
            var,
            reason: "value is not valid UTF-8".to_owned(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_range_accepts_bounds() {
        assert_eq!(check_range("X", 1u32, 1..=10).unwrap(), 1);
        assert_eq!(check_range("X", 10u32, 1..=10).unwrap(), 10);
    }

    #[test]
    fn check_range_rejects_outside() {
        assert!(matches!(
            check_range("X", 0u32, 1..=10),
            Err(ConfigError::Invalid { var: "X", .. })
        ));
        assert!(check_range("X", 11u32, 1..=10).is_err());
    }
}
