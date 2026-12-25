use std::str::FromStr;

fn split_key_value(param: &str) -> (&str, Option<&str>) {
    param
        .split_once(":")
        .map(|(k, v)| (k, Some(v)))
        .unwrap_or((param, None))
}

fn parse_value_to_param<T>(value: &str) -> Result<T, String>
where
    T: FromStr,
    T::Err: ToString,
{
    match value.parse() {
        Ok(v) => Ok(v),
        Err(e) => Err(e.to_string()),
    }
}

fn parse_required_value_to_param<T>(key: &str, value: Option<&str>) -> Result<T, String>
where
    T: FromStr,
    T::Err: ToString,
{
    value.map_or(
        Err(format!("Key {key} require value to be set")),
        parse_value_to_param,
    )
}

/// A set of parameters which can be added to `include` and `rustdoc_include` preprocessors. Those parameters
/// can be used to modify included lines.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct IncludeLinksParams {
    pub(super) strip_start: u16,
}

impl IncludeLinksParams {
    /// Parse [`IncludeLinksParams`] from iterator of `&str` items. Each element should be a key and
    /// optional value separated by `:` sign like `strip_start:4`.
    ///
    /// # Errors
    /// Can return an error in cases when:
    /// - Unknown parameter name passed;
    /// - Parameter has invalid value;
    /// - Parameter require value but it's not set.
    pub(super) fn parse<'a>(raw_params: impl Iterator<Item = &'a str>) -> Result<Self, String> {
        let mut result = Self::default();

        for raw_param in raw_params {
            let raw_param = raw_param.trim();

            if raw_param.is_empty() {
                continue;
            }

            let (key, value) = split_key_value(raw_param);

            match key {
                "strip_start" => result.strip_start = parse_required_value_to_param(key, value)?,
                _ => Err(format!("Unknown parameter: {key}"))?,
            }
        }

        Ok(result)
    }

    pub(super) fn process_line(&self, line: &str) -> String {
        line.chars().skip(self.strip_start as usize).collect()
    }
}
