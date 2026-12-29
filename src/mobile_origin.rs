//! Lexical origin checks shared by local settings and mobile transports.
fn label(value: &str) -> bool {
    let ascii = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !value.is_empty()
        && value.len() <= 63
        && ascii(value.as_bytes()[0])
        && ascii(value.as_bytes()[value.len() - 1])
        && value.bytes().all(|b| ascii(b) || b == b'-')
}

pub(crate) fn tailnet_host(host: &str) -> bool {
    host.strip_suffix(".ts.net")
        .and_then(|value| value.split_once('.'))
        .is_some_and(|(node, tailnet)| label(node) && label(tailnet))
}

#[cfg(any(feature = "mobile-token-lab", feature = "mobile-trust-experimental"))]
pub(crate) fn authority(origin: &str) -> Option<&str> {
    let value = origin.strip_prefix("https://")?;
    let host = if let Some((host, port)) = value.split_once(':') {
        let number: u16 = port.parse().ok()?;
        if number == 0 || number == 443 || number.to_string() != port {
            return None;
        }
        host
    } else {
        value
    };
    tailnet_host(host).then_some(value)
}

#[cfg(any(
    feature = "mobile-studio-transport",
    feature = "mobile-trust-lab",
    feature = "mobile-trust-experimental"
))]
pub(crate) fn studio(origin: &str) -> bool {
    origin.ends_with(":10443") && authority(origin).is_some()
}
