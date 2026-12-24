//! Turns what was typed into the address bar into a URL.

use std::{net::Ipv4Addr, path::Path};

use url::{Host, Url};

use crate::settings::Search;

/// Returns the URL to load, or `None` for blank input. Anything that does not
/// look like an address, including `javascript:`, becomes a web search.
pub fn resolve(input: &str, engine: Search) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    // Network paths are left out: opening one sends the user's Windows login to that server.
    if Path::new(input).is_absolute()
        && !input.starts_with(['\\', '/'])
        && let Ok(url) = Url::from_file_path(input)
    {
        return Some(url.into());
    }
    Some(as_address(input).unwrap_or_else(|| search(input, engine)))
}

/// Whether opening this address would make Windows log in to another computer,
/// which hands that computer the user's name and password hash.
pub fn is_network_file(url: &str) -> bool {
    Url::parse(url)
        .is_ok_and(|url| url.scheme() == "file" && (url.host().is_some() || url.to_file_path().is_err()))
}

/// The same address without the codes that only tell sites where a visitor came from,
/// or `None` if it has none. The rest stays exactly as it was.
pub fn without_tracking(url: &str) -> Option<String> {
    const CODES: [&str; 18] = [
        "fbclid",
        "gclid",
        "dclid",
        "gbraid",
        "wbraid",
        "msclkid",
        "yclid",
        "twclid",
        "ttclid",
        "igshid",
        "srsltid",
        "mc_eid",
        "mkt_tok",
        "vero_id",
        "oly_enc_id",
        "oly_anon_id",
        "_hsenc",
        "_hsmi",
    ];
    let (address, fragment) = url.split_at(url.find('#').unwrap_or(url.len()));
    let (page, query) = address.split_once('?')?;
    let is_code = |part: &&str| {
        let name = part.split('=').next().unwrap_or_default();
        name.starts_with("utm_") || CODES.contains(&name)
    };
    let kept: Vec<&str> = query.split('&').filter(|part| !is_code(part)).collect();
    if kept.len() == query.split('&').count() {
        return None;
    }
    let mark = if kept.is_empty() { "" } else { "?" };
    Some(format!("{page}{mark}{}{fragment}", kept.join("&")))
}

fn as_address(input: &str) -> Option<String> {
    if input.contains(char::is_whitespace) {
        return None;
    }
    if let Ok(url) = Url::parse(input)
        && matches!(url.scheme(), "http" | "https" | "file" | "about")
        && !is_network_file(input)
    {
        return Some(url.into());
    }

    let authority = input.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None; // an e-mail address, not a site
    }
    let mut url = Url::parse(&format!("http://{input}")).ok()?;
    let is_public_name = match url.host()? {
        Host::Domain("localhost") | Host::Ipv6(_) => false,
        // `Url` reads "3.14" as 3.0.0.14, so insist on a full dotted quad.
        Host::Ipv4(_) => {
            authority.split(':').next()?.parse::<Ipv4Addr>().ok()?;
            false
        }
        Host::Domain(name) if name.contains('.') && !name.starts_with('.') && !name.ends_with('.') => true,
        Host::Domain(_) => return None,
    };
    if is_public_name {
        url.set_scheme("https").ok()?;
    }
    Some(url.into())
}

fn search(query: &str, engine: Search) -> String {
    let mut url = Url::parse(engine.page()).expect("constant URL is valid");
    url.query_pairs_mut().append_pair("q", query);
    url.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn check(input: &str, expected: &str) {
        assert_eq!(resolve(input, Search::Google).as_deref(), Some(expected), "input: {input}");
    }

    #[test]
    fn addresses_are_opened() {
        check(" example.com ", "https://example.com/");
        check("example.com/a?b=c#d", "https://example.com/a?b=c#d");
        check("example.com:8443/x", "https://example.com:8443/x");
        check("http://example.com", "http://example.com/");
        check("árvíztűrő.hu", "https://xn--rvztr-wqa0gx3bwi.hu/");
    }

    #[test]
    fn local_addresses_use_plain_http() {
        check("localhost:3000", "http://localhost:3000/");
        check("192.168.1.1", "http://192.168.1.1/");
    }

    #[test]
    fn local_files_open_but_network_paths_do_not() {
        check(r"C:\My pages\á.html", "file:///C:/My%20pages/%C3%A1.html");
        check("file:///C:/a.html", "file:///C:/a.html");
        for path in [
            r"\\server\share\a.html",
            "//server/share",
            r"\\?\UNC\server\a",
            "file.html/../..",
            "file://server/share/a.html",
            r"file:\\server\share\a.html",
            "file:////server/share/a.html",
            "file:///%5C%5Cserver/share/a.html",
        ] {
            assert!(!resolve(path, Search::Google).unwrap().starts_with("file:"), "{path}");
        }
    }

    #[test]
    fn everything_else_is_searched() {
        check("rust lang", "https://www.google.com/search?q=rust+lang");
        check("c++ & rust", "https://www.google.com/search?q=c%2B%2B+%26+rust");
        check("hellbender", "https://www.google.com/search?q=hellbender");
        check("3.14", "https://www.google.com/search?q=3.14");
        check("me@example.com", "https://www.google.com/search?q=me%40example.com");
        check("javascript:alert(1)", "https://www.google.com/search?q=javascript%3Aalert%281%29");
    }

    #[test]
    fn every_engine_gets_the_query() {
        for (engine, start) in [
            (Search::DuckDuckGo, "https://duckduckgo.com/?q="),
            (Search::Bing, "https://www.bing.com/search?q="),
            (Search::Brave, "https://search.brave.com/search?q="),
        ] {
            assert_eq!(resolve("a b", engine), Some(format!("{start}a+b")));
        }
    }

    #[test]
    fn blank_input_does_nothing() {
        assert_eq!(resolve("  ", Search::Google), None);
    }

    #[test]
    fn tracking_codes_go_and_the_rest_stays() {
        let clean = |url| without_tracking(url).unwrap();
        assert_eq!(
            clean("https://a.hu/x?utm_source=b&id=1%20&&q&fbclid=c#utm_d=1"),
            "https://a.hu/x?id=1%20&&q#utm_d=1"
        );
        assert_eq!(clean("https://a.hu/?gclid=1"), "https://a.hu/");
        for url in [
            "https://a.hu/",
            "https://a.hu/?q=utm_source",
            "https://a.hu/#?fbclid=1",
            "https://a.hu/?my_gclid=1",
        ] {
            assert_eq!(without_tracking(url), None, "{url}");
        }
    }
}
