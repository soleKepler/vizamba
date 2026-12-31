//! Small helpers for reading what a server sends without trusting how much it sends.

/// Why a capped read stopped.
pub(crate) enum CapError {
    Network(reqwest::Error),
    TooBig,
}

/// The whole body of `resp`, refusing more than `max` bytes (by its announced length, and
/// by what actually arrives, so a server that lies or streams without end is stopped too).
pub(crate) async fn read_capped(resp: reqwest::Response, max: u64) -> Result<Vec<u8>, CapError> {
    read_capped_with(resp, max, |_, _| {}).await
}

/// `read_capped`, telling `seen` after every piece how many bytes there are so far and how many are announced.
pub(crate) async fn read_capped_with(mut resp: reqwest::Response, max: u64, mut seen: impl FnMut(u64, Option<u64>)) -> Result<Vec<u8>, CapError> {
    let total = resp.content_length();
    if total.is_some_and(|n| n > max) {
        return Err(CapError::TooBig);
    }
    let mut out: Vec<u8> = Vec::new();
    seen(0, total);
    while let Some(chunk) = resp.chunk().await.map_err(CapError::Network)? {
        if out.len() as u64 + chunk.len() as u64 > max {
            return Err(CapError::TooBig);
        }
        out.extend_from_slice(&chunk);
        seen(out.len() as u64, total);
    }
    Ok(out)
}

/// Is this address plain `http://` to a machine that is not on the user's own network? (Then
/// the password token and everything else travels where others can read it.)
pub fn is_exposed_plain_http(address: &str) -> bool {
    let typed = address.trim();
    let Ok(url) = url::Url::parse(&if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") }) else { return false };
    if url.scheme() != "http" {
        return false;
    }
    match url.host() {
        Some(url::Host::Domain(d)) => !(d == "localhost" || d.ends_with(".local") || d.ends_with(".lan") || d.ends_with(".home.arpa") || !d.contains('.')),
        Some(url::Host::Ipv4(ip)) => !(ip.is_private() || ip.is_loopback() || ip.is_link_local()),
        Some(url::Host::Ipv6(ip)) => !(ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_is_only_fine_on_the_own_network() {
        assert!(is_exposed_plain_http("http://music.example.com"));
        assert!(is_exposed_plain_http("http://93.184.216.34:4533"));
        assert!(!is_exposed_plain_http("https://music.example.com"));
        assert!(!is_exposed_plain_http("music.example.com"), "no scheme means https");
        assert!(!is_exposed_plain_http("http://192.168.1.20:4533"));
        assert!(!is_exposed_plain_http("http://localhost:4533"));
        assert!(!is_exposed_plain_http("http://nas"));
        assert!(!is_exposed_plain_http("http://nas.local"));
        assert!(!is_exposed_plain_http("http://127.0.0.1:4533"));
    }
}
