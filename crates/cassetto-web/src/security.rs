//! Prüfungen am Rand: erlaubte Host-Namen (Schutz gegen DNS-Rebinding),
//! Herkunft schreibender Anfragen (CSRF, zusätzlich zu SameSite=Strict),
//! Cookie lesen, Gerätename aus dem User-Agent.

use std::net::IpAddr;

pub const COOKIE: &str = "cassetto_session";
/// 1 Jahr
pub const COOKIE_MAX_AGE: u64 = 365 * 24 * 3600;

/// Host ohne Port (IPv6 in eckigen Klammern).
pub fn host_name(host: &str) -> &str {
    let h = host.trim();
    if let Some(rest) = h.strip_prefix('[') {
        return rest.split(']').next().unwrap_or("");
    }
    match h.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => h,
    }
}

/// Nur Namen im Heimnetz: IP-Adressen, `localhost`, Namen ohne Punkt und
/// lokale Domains (`.local`, `.fritz.box`, `.home.arpa`, `.lan`, `.home`,
/// `.internal`). Eine fremde Domain, die per DNS-Rebinding auf den Cassetto
/// zeigt, wird abgewiesen.
pub fn host_allowed(host: &str) -> bool {
    let name = host_name(host).to_ascii_lowercase();
    if name.is_empty() {
        return false;
    }
    if name.parse::<IpAddr>().is_ok() || name == "localhost" {
        return true;
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return false;
    }
    let name = name.trim_end_matches('.');
    !name.contains('.')
        || [
            ".local",
            ".fritz.box",
            ".home.arpa",
            ".lan",
            ".home",
            ".internal",
        ]
        .iter()
        .any(|s| name.ends_with(s))
}

/// Schreibende Anfrage: `Origin` (sonst `Referer`) muss genau dieser Host
/// sein. Fehlen beide, wird abgelehnt (Browser schicken `Origin` bei
/// fetch-POST immer mit).
pub fn same_origin(host: Option<&str>, origin: Option<&str>, referer: Option<&str>) -> bool {
    let Some(host) = host.map(str::trim).filter(|h| !h.is_empty()) else {
        return false;
    };
    let matches = |url: &str| {
        let rest = url
            .strip_prefix("http://")
            .or_else(|| url.strip_prefix("https://"));
        match rest {
            Some(r) => {
                let authority = r.split('/').next().unwrap_or("");
                authority.eq_ignore_ascii_case(host)
            }
            None => false,
        }
    };
    match (origin, referer) {
        (Some(o), _) if o != "null" => matches(o),
        (_, Some(r)) => matches(r),
        _ => false,
    }
}

/// Wert eines Cookies aus dem `Cookie`-Header.
pub fn cookie<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == name).then_some(v.trim())
    })
}

pub fn set_cookie(token: &str) -> String {
    format!("{COOKIE}={token}; Path=/; Max-Age={COOKIE_MAX_AGE}; HttpOnly; SameSite=Strict")
}

pub fn clear_cookie() -> String {
    format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Strict")
}

/// Lesbarer Name aus dem User-Agent, z. B. „iPhone · Safari“.
pub fn device_name(ua: &str) -> String {
    let os = if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Macintosh") {
        "Mac"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        "Browser"
    };
    let browser = if ua.contains("Edg/") {
        Some("Edge")
    } else if ua.contains("Firefox/") || ua.contains("FxiOS") {
        Some("Firefox")
    } else if ua.contains("Chrome/") || ua.contains("CriOS") {
        Some("Chrome")
    } else if ua.contains("Safari/") {
        Some("Safari")
    } else if ua.starts_with("curl/") {
        Some("curl")
    } else {
        None
    };
    match browser {
        Some(b) => format!("{os} · {b}"),
        None => os.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        for ok in [
            "cassetto.local",
            "cassetto.local:8080",
            "192.168.1.20",
            "192.168.1.20:80",
            "[fe80::1]:80",
            "localhost:8080",
            "cassetto",
            "cassetto.fritz.box",
            "CASSETTO.LOCAL",
        ] {
            assert!(host_allowed(ok), "{ok}");
        }
        for bad in [
            "evil.com",
            "cassetto.local.evil.com",
            "",
            "a b",
            "x.example:80",
        ] {
            assert!(!host_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn origins() {
        let h = Some("192.168.1.20");
        assert!(same_origin(h, Some("http://192.168.1.20"), None));
        assert!(!same_origin(h, Some("http://evil.com"), None));
        assert!(!same_origin(h, Some("http://192.168.1.20.evil.com"), None));
        assert!(same_origin(h, None, Some("http://192.168.1.20/#suchen")));
        assert!(!same_origin(h, None, None));
        assert!(!same_origin(h, Some("null"), None));
        assert!(!same_origin(None, Some("http://192.168.1.20"), None));
        assert!(same_origin(
            Some("cassetto.local:8080"),
            Some("http://cassetto.local:8080"),
            None
        ));
    }

    #[test]
    fn cookies_and_names() {
        assert_eq!(
            cookie("a=1; cassetto_session=abc ; b=2", COOKIE),
            Some("abc")
        );
        assert_eq!(cookie("a=1", COOKIE), None);
        assert!(set_cookie("x").contains("HttpOnly; SameSite=Strict"));
        assert_eq!(
            device_name(
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"
            ),
            "iPhone · Safari"
        );
        assert_eq!(
            device_name(
                "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36"
            ),
            "Android · Chrome"
        );
        assert_eq!(device_name("curl/8.7.1"), "Browser · curl");
    }
}
