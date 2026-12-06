//! Microsoft Update Catalog client: finds Microsoft-signed drivers by hardware ID and resolves their download links.
//! Only runs when the user clicks Check.

// Used by the Driver Center matcher and installer, which come next.
#![allow(dead_code)]

use crate::update::http;

const BASE: &str = "https://www.catalog.update.microsoft.com";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub products: String,
    pub classification: String,
    /// YYYY-MM-DD
    pub date: String,
    pub version: String,
    pub size: String,
}

/// Exact-match search for one hardware ID.
// shortcut: reads only the first results page (25 rows, the Catalog's order); add paging/sorting postbacks if matches go missing.
pub fn search(hwid: &str) -> Result<Vec<Entry>, String> {
    let url = format!("{BASE}/Search.aspx?q={}", encode(&format!("\"{hwid}\"")));
    // A non-200 status means throttling or an outage; other errors (offline) keep their own wording.
    let html = http::get_text(&url, 4 << 20).map_err(|e| if e.starts_with("The server answered") { BUSY.to_string() } else { e })?;
    parse_page(&html)
}

const BUSY: &str = "The Microsoft Update Catalog didn't answer properly (it may be limiting requests). Try again in a few minutes.";

/// Rows, or an empty list only on the real "no results" page; anything else (throttling, error pages) is an error.
pub fn parse_page(html: &str) -> Result<Vec<Entry>, String> {
    let entries = parse_search(html);
    if entries.is_empty() && !html.contains("id=\"ctl00_catalogBody_noResults\"") {
        return Err(BUSY.into());
    }
    Ok(entries)
}

/// The direct download link of one update.
pub fn download_url(id: &str) -> Result<String, String> {
    if !valid_guid(id) {
        return Err("That isn't a valid update id.".into());
    }
    let ids = format!(r#"[{{"size":0,"languages":"","uidInfo":"{id}","updateID":"{id}"}}]"#);
    let text = http::post_form(&format!("{BASE}/DownloadDialog.aspx"), &format!("updateIDs={}", encode(&ids)), 1 << 20)?;
    match parse_download(&text) {
        Some(url) if allowed_host(&url) => Ok(url),
        Some(_) => Err("The Microsoft Update Catalog pointed to a download outside Microsoft's servers.".into()),
        None => Err("The Microsoft Update Catalog didn't give a download link.".into()),
    }
}

/// Drivers made for this kind of PC: Windows 11, or Windows 10 builds that aren't ARM64- or 32-bit-only.
pub fn for_this_pc(e: &Entry) -> bool {
    let p = e.products.to_ascii_lowercase();
    let other_arch = p.contains("arm64") || (p.contains("x86") && !p.contains("x64"));
    p.contains("windows 11") || (p.contains("windows 10") && !other_arch)
}

pub fn parse_search(html: &str) -> Vec<Entry> {
    html.split("goToDetails(\"")
        .skip(1)
        .filter_map(|chunk| {
            let id = chunk.split('"').next().filter(|id| valid_guid(id))?;
            let cell = |n: u8| cell(html, &format!("id=\"{id}_C{n}_R"), "</td>");
            Some(Entry {
                id: id.to_string(),
                title: cell(1),
                products: cell(2),
                classification: cell(3),
                date: iso_date(&cell(4)),
                version: cell(5),
                size: self::cell(html, &format!("id=\"{id}_size\""), "</span>"),
            })
        })
        .collect()
}

pub fn parse_download(text: &str) -> Option<String> {
    let rest = text.split("downloadInformation[0].files[0].url").nth(1)?;
    let rest = &rest[rest.find('\'')? + 1..];
    Some(rest[..rest.find('\'')?].to_string())
}

pub fn allowed_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    // A port or user info would hide the real host.
    !host.contains([':', '@']) && (host.ends_with(".download.windowsupdate.com") || host.ends_with(".update.microsoft.com"))
}

/// The plain text of the element whose opening tag contains `marker`, up to `end`.
fn cell(html: &str, marker: &str, end: &str) -> String {
    let Some(start) = html.find(marker) else { return String::new() };
    let rest = &html[start..];
    let Some(open) = rest.find('>') else { return String::new() };
    let rest = &rest[open + 1..];
    let inner = &rest[..rest.find(end).unwrap_or(rest.len())];
    let mut text = String::new();
    let mut in_tag = false;
    for c in inner.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = text.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'");
    text.replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// M/D/YYYY to YYYY-MM-DD; anything else is kept as it is.
fn iso_date(s: &str) -> String {
    let parts: Vec<u32> = s.split('/').filter_map(|p| p.parse().ok()).collect();
    match parts[..] {
        [m, d, y] if s.split('/').count() == 3 => format!("{y:04}-{m:02}-{d:02}"),
        _ => s.to_string(),
    }
}

fn valid_guid(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_page() {
        let list = parse_search(include_str!("fixtures/search.html"));
        assert_eq!(list.len(), 3);
        let e = &list[0];
        assert_eq!(e.id, "afe7873f-bde5-4ac0-a483-ecbb22c1e647");
        assert_eq!(e.title, "Realtek Net Driver Update (1125.33.50.909)");
        assert!(e.products.starts_with("Windows 11 Client, version 26H1 and later, Servicing Drivers"), "{}", e.products);
        assert!(e.products.contains("Upgrade & Servicing"));
        assert_eq!(e.classification, "Drivers (Networking)");
        assert_eq!(e.date, "2026-09-08");
        assert_eq!(e.version, "1125.33.50.909");
        assert_eq!(e.size, "334 KB");
        assert_eq!(list[2].id, "e3ac8324-7352-4743-9c16-2086960b3068");
        assert!(list.iter().all(for_this_pc));
    }

    #[test]
    fn no_results_page_is_empty() {
        assert!(parse_search(include_str!("fixtures/search_none.html")).is_empty());
    }

    #[test]
    fn tells_no_results_from_errors() {
        assert_eq!(parse_page(include_str!("fixtures/search.html")).unwrap().len(), 3);
        assert_eq!(parse_page(include_str!("fixtures/search_none.html")), Ok(vec![]));
        assert_eq!(parse_page(include_str!("fixtures/search_error.html")), Err(BUSY.to_string()));
        assert_eq!(parse_page(""), Err(BUSY.to_string()));
    }

    #[test]
    fn keeps_drivers_for_this_pc() {
        let e = |p: &str| Entry {
            id: String::new(),
            title: String::new(),
            products: p.into(),
            classification: String::new(),
            date: String::new(),
            version: String::new(),
            size: String::new(),
        };
        assert!(for_this_pc(&e("Windows 11 Client, version 24H2 and later, Servicing Drivers")));
        assert!(for_this_pc(&e("Windows 10 and later drivers")));
        assert!(for_this_pc(&e("Windows 10 and later drivers, x64, x86")));
        assert!(!for_this_pc(&e("Windows 10 and later drivers, ARM64")));
        assert!(!for_this_pc(&e("Windows 10 S and Later Servicing Drivers x86")));
        assert!(!for_this_pc(&e("Windows 7, Windows 8.1")));
    }

    #[test]
    fn parses_download_dialog() {
        let url = parse_download(include_str!("fixtures/download.html")).unwrap();
        assert_eq!(url, "https://catalog.s.download.windowsupdate.com/d/msdownload/update/driver/drvs/2026/12/cd932876-5565-4fea-bd7e-bf0523030c1f_882a8c2d4749b1c9c230d7256dd5b141d6e86c0d.cab");
        assert!(allowed_host(&url));
        assert_eq!(parse_download("no links here"), None);
    }

    #[test]
    fn only_microsoft_download_hosts() {
        assert!(allowed_host("https://download.update.microsoft.com/x.cab"));
        assert!(!allowed_host("http://catalog.s.download.windowsupdate.com/x.cab"));
        assert!(!allowed_host("https://evil.com/download.windowsupdate.com/x.cab"));
        assert!(!allowed_host("https://download.windowsupdate.com.evil.com/x.cab"));
        assert!(!allowed_host("https://evil.com#.update.microsoft.com"));
        assert!(!allowed_host("https://a.update.microsoft.com@evil.com/x"));
        assert!(!allowed_host("https://update.microsoft.com.evil.com:443/x"));
    }

    #[test]
    fn small_helpers() {
        assert!(valid_guid("afe7873f-bde5-4ac0-a483-ecbb22c1e647"));
        assert!(!valid_guid("afe7873f-bde5-4ac0-a483-ecbb22c1e64\""));
        assert!(!valid_guid("afe7873fxbde5-4ac0-a483-ecbb22c1e647"));
        assert_eq!(encode("\"PCI\\VEN_10EC&DEV_8125\""), "%22PCI%5CVEN_10EC%26DEV_8125%22");
        assert_eq!(iso_date("12/31/2025"), "2025-12-31");
        assert_eq!(iso_date("n/a"), "n/a");
        assert!(download_url("not-a-guid").is_err());
    }

    #[test]
    #[ignore = "asks the Microsoft Update Catalog (network)"]
    fn live_search() {
        let list = search(r"PCI\VEN_10EC&DEV_8125").unwrap();
        for e in &list {
            println!(
                "{} | {} | {} | {} | {} | {} | {} | this PC: {}",
                e.id,
                e.title,
                e.date,
                e.version,
                e.size,
                e.classification,
                e.products,
                for_this_pc(e)
            );
        }
        let first = list.first().expect("no results");
        println!("download: {}", download_url(&first.id).unwrap());
    }
}
