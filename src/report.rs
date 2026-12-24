//! Counts what the shield stopped, by who would have received the request.
//! It never notes which page the user was on.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::{block::host, tabs::TabId};

/// Requests by site, such as "doubleclick.net".
pub type Counts = BTreeMap<String, u64>;

#[derive(Default)]
pub struct Report {
    /// On the page each tab shows now.
    pages: HashMap<TabId, Counts>,
    /// Not in the store yet.
    unsaved: Counts,
}

impl Report {
    pub fn new_page(&mut self, tab: TabId) {
        self.pages.remove(&tab);
    }

    pub fn add(&mut self, tab: TabId, url: &str) {
        let Some(host) = host(url) else { return };
        let site = site(&host);
        *self.pages.entry(tab).or_default().entry(site.into()).or_default() += 1;
        *self.unsaved.entry(site.into()).or_default() += 1;
    }

    pub fn page(&self, tab: TabId) -> Summary {
        self.pages.get(&tab).map(summary).unwrap_or_default()
    }

    pub fn take_unsaved(&mut self) -> Counts {
        std::mem::take(&mut self.unsaved)
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub total: u64,
    /// The most frequent first.
    pub owners: Vec<(String, u64)>,
}

pub fn summary(counts: &Counts) -> Summary {
    let mut owners = BTreeMap::<&str, u64>::new();
    for (site, count) in counts {
        *owners.entry(owner(site)).or_default() += count;
    }
    let mut owners: Vec<_> = owners.into_iter().map(|(name, count)| (name.to_owned(), count)).collect();
    owners.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    Summary { total: counts.values().sum(), owners }
}

/// The part of a host that somebody registered.
// ponytail: a guess at "co.uk" and its like; only ever shown, never used to decide.
fn site(host: &str) -> &str {
    if host.parse::<std::net::Ipv4Addr>().is_ok() || host.starts_with('[') {
        return host;
    }
    let mut labels = host.rsplit('.');
    let short = labels.next().is_some_and(|last| last.len() == 2)
        && labels
            .next()
            .is_some_and(|label| ["co", "com", "net", "org", "gov", "ac", "edu"].contains(&label));
    host.rmatch_indices('.').nth(if short { 2 } else { 1 }).map_or(host, |(dot, _)| &host[dot + 1..])
}

/// The company behind a site, if it is one of the big ones; else the site itself.
fn owner(site: &str) -> &str {
    match site {
        "doubleclick.net"
        | "google-analytics.com"
        | "googlesyndication.com"
        | "googletagmanager.com"
        | "googletagservices.com"
        | "googleadservices.com"
        | "google.com"
        | "youtube.com"
        | "admob.com"
        | "2mdn.net"
        | "adtrafficquality.google" => "Google",
        "facebook.com" | "facebook.net" | "fbcdn.net" | "instagram.com" => "Meta (Facebook)",
        "amazon-adsystem.com" | "assoc-amazon.com" => "Amazon",
        "clarity.ms" | "bing.com" | "adnxs.com" | "adnxs-simple.com" | "linkedin.com" | "licdn.com" => {
            "Microsoft"
        }
        "omtrdc.net" | "demdex.net" | "everesttech.net" | "2o7.net" | "adobedtm.com" => "Adobe",
        "tiktok.com" | "ttwstatic.com" | "tiktokw.us" => "TikTok",
        "twitter.com" | "ads-twitter.com" | "x.com" | "t.co" => "X (Twitter)",
        "yandex.ru" | "yandex.net" | "yandex.com" => "Yandex",
        "criteo.com" | "criteo.net" => "Criteo",
        "gemius.pl" | "gemius.com" | "gemius.hu" => "Gemius",
        "taboola.com" | "taboolasyndication.com" => "Taboola",
        "outbrain.com" | "outbrainimg.com" => "Outbrain",
        "hotjar.com" | "hotjar.io" => "Hotjar",
        site => site,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_shrink_to_what_was_registered() {
        assert_eq!(site("stats.g.doubleclick.net"), "doubleclick.net");
        assert_eq!(site("ads.example.co.uk"), "example.co.uk");
        assert_eq!(site("a.b.hu"), "b.hu");
        assert_eq!((site("b.hu"), site("localhost"), site("127.0.0.1")), ("b.hu", "localhost", "127.0.0.1"));
    }

    #[test]
    fn a_page_counts_by_company_until_the_next_one() {
        let (mut report, tab) = (Report::default(), crate::tabs::Tabs::default().open());
        for url in
            ["https://www.google-analytics.com/a", "https://x.criteo.com/", "https://ad.doubleclick.net/"]
        {
            report.add(tab, url);
        }
        report.add(tab, "not an address");
        let expected = Summary { total: 3, owners: vec![("Google".into(), 2), ("Criteo".into(), 1)] };
        assert_eq!(report.page(tab), expected);
        report.new_page(tab);
        assert_eq!(report.page(tab), Summary::default());
        assert_eq!((summary(&report.take_unsaved()), report.take_unsaved().len()), (expected, 0));
    }
}
