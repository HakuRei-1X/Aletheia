//! One user-approved read. No browsing agent, redirects, page scripts or tool calls.
use dom_query::Document;
use serde::{Deserialize, Serialize};
use sl_envy_engine::{media::background_command, safety};
use std::{
    io::Write,
    net::{IpAddr, ToSocketAddrs},
    process::Stdio,
};
use tauri::Url;

const LINK_ERROR: &str =
    "Use a public HTTPS page without sign-in details or a private network address.";
const UNAVAILABLE: &str =
    "Could not read that source. Try a smaller public page or check your connection.";
const NO_RESULTS: &str = "No readable references found. Try other words or a public article.";
const LIMIT: usize = 1_048_576;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Wiki,
    Web,
    Link,
}

#[derive(Debug, Serialize)]
pub struct Reference {
    title: String,
    url: String,
    excerpt: String,
}

fn web_key() -> Option<String> {
    std::env::var("BRAVE_SEARCH_API_KEY").ok().filter(|key| {
        !key.is_empty() && key.len() <= 256 && key.bytes().all(|b| b.is_ascii_graphic())
    })
}

#[tauri::command]
pub fn has_web_search() -> bool {
    web_key().is_some()
}

fn link(input: &str) -> Result<Url, String> {
    if input.len() > 2048
        || !input.starts_with("https://")
        || input.contains('\\')
        || input.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(LINK_ERROR.into());
    }
    let mut url = Url::parse(input).map_err(|_| LINK_ERROR)?;
    let host = url.domain().ok_or(LINK_ERROR)?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !host.contains('.')
        || host.len() > 253
        || host.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || [
            ".localhost",
            ".local",
            ".internal",
            ".home",
            ".lan",
            ".onion",
            ".arpa",
        ]
        .iter()
        .any(|s| host.ends_with(s))
        || url.query_pairs().any(|(key, _)| {
            let name = key.to_lowercase();
            [
                "token",
                "session",
                "password",
                "secret",
                "signature",
                "auth",
                "credential",
                "api_key",
                "apikey",
                "access_key",
                "code",
                "sig",
                "key",
            ]
            .iter()
            .any(|k| name.contains(k))
        })
    {
        return Err(LINK_ERROR.into());
    }
    url.set_fragment(None);
    Ok(url)
}

// Pin a validated IPv4 address for this request. IPv6-only hosts are unsupported.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => !matches!(
            ip.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
        ),
        IpAddr::V6(_) => false,
    }
}

fn request(source: Source, input: &str) -> Result<Url, String> {
    if let Some(reason) = safety::screen_request(input) {
        return Err(reason.message().into());
    }
    if source == Source::Link {
        return link(input);
    }
    if input.is_empty()
        || input.chars().count() > 180
        || input.contains("://")
        || input.contains(['\\', '@'])
        || input.chars().any(char::is_control)
    {
        return Err("Enter a short search phrase without links or personal details.".into());
    }
    let mut url = Url::parse(if source == Source::Wiki {
        "https://en.wikipedia.org/w/rest.php/v1/search/page?limit=4"
    } else {
        "https://api.search.brave.com/res/v1/web/search?count=4&safesearch=strict&text_decorations=false"
    }).map_err(|_| UNAVAILABLE)?;
    url.query_pairs_mut().append_pair("q", input);
    Ok(url)
}

fn fetch(url: &Url, key: Option<&str>) -> Result<(String, String), String> {
    let host = url.domain().ok_or(LINK_ERROR)?;
    if key.is_some() && host != "api.search.brave.com" {
        return Err(LINK_ERROR.into());
    }
    if ["HTTPS_PROXY", "ALL_PROXY", "https_proxy", "all_proxy"]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        return Err("Reference checks are unavailable with a proxy configured.".into());
    }
    let addresses: Vec<_> = (host, 443)
        .to_socket_addrs()
        .map_err(|_| UNAVAILABLE)?
        .map(|addr| addr.ip())
        .filter(IpAddr::is_ipv4)
        .collect();
    if addresses.is_empty() || !addresses.iter().copied().all(public) {
        return Err(LINK_ERROR.into());
    }
    #[cfg(windows)]
    let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(UNAVAILABLE)?)
        .join("System32")
        .join("curl.exe");
    #[cfg(not(windows))]
    let curl = "curl";
    let mut cmd = background_command(curl);
    cmd.args([
        "--disable",
        "--silent",
        "--fail",
        "--globoff",
        "--proto",
        "=https",
        "--ipv4",
        "--max-time",
        "12",
        "--connect-timeout",
        "6",
        "--max-filesize",
        &LIMIT.to_string(),
        "--resolve",
        &format!("{host}:443:{}", addresses[0]),
        "--user-agent",
        concat!(
            "SlEnvyStudio/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/HakuRei-1X/sl-envy)"
        ),
        "--write-out",
        "\n%{response_code}\t%{content_type}",
        "--url",
        url.as_str(),
    ]);
    if key.is_some() {
        cmd.args(["--header", "@-"]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    let mut stdin = child.stdin.take().ok_or(UNAVAILABLE)?;
    let sent = key.map(|token| writeln!(stdin, "X-Subscription-Token: {token}"));
    drop(stdin);
    let response = child.wait_with_output().map_err(|_| UNAVAILABLE)?;
    if sent.is_some_and(|s| s.is_err())
        || !response.status.success()
        || response.stdout.len() > LIMIT + 512
    {
        return Err(UNAVAILABLE.into());
    }
    let text = String::from_utf8_lossy(&response.stdout);
    let (body, meta) = text.rsplit_once('\n').ok_or(UNAVAILABLE)?;
    let (status, mime) = meta.split_once('\t').ok_or(UNAVAILABLE)?;
    if status != "200" {
        return Err(
            "The page redirected or was unavailable. Paste the final public URL to check it."
                .into(),
        );
    }
    Ok((
        body.to_owned(),
        mime.split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase(),
    ))
}

fn plain(raw: &str, n: usize) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(n)
        .collect()
}

fn entry(title: &str, url: &str, excerpt: &str) -> Option<Reference> {
    let url = link(url).ok()?.to_string();
    let title = plain(title, 120);
    let excerpt = plain(excerpt, 360);
    if (title.is_empty() && excerpt.is_empty())
        || safety::screen_output(&format!("{title} {excerpt} {url}")).is_some()
    {
        return None;
    }
    Some(Reference {
        title,
        url,
        excerpt,
    })
}

fn parse(source: Source, url: &Url, body: &str, mime: &str) -> Result<Vec<Reference>, String> {
    let results: Vec<_> = if source == Source::Link {
        let item = match mime {
            "text/plain" => entry(url.domain().unwrap_or("Page"), url.as_str(), body),
            "text/html" | "application/xhtml+xml" => {
                let doc = Document::from(body);
                doc.select(
                    "script, style, noscript, iframe, template, svg, form, nav, footer, [hidden]",
                )
                .remove();
                let title = doc.select("title").first().text().to_string();
                let desc = doc
                    .select("meta[name='description'], meta[property='og:description']")
                    .first()
                    .attr("content")
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let paragraph = doc
                    .select("article p,main p,p")
                    .iter()
                    .map(|p| p.text().to_string())
                    .find(|s| s.trim().chars().count() > 45)
                    .unwrap_or_default();
                entry(
                    &title,
                    url.as_str(),
                    if desc.trim().is_empty() {
                        &paragraph
                    } else {
                        &desc
                    },
                )
            }
            _ => return Err("Only public HTML and plain text pages are supported.".into()),
        };
        item.into_iter().collect()
    } else {
        if mime != "application/json" {
            return Err(UNAVAILABLE.into());
        }
        let json: serde_json::Value = serde_json::from_str(body).map_err(|_| UNAVAILABLE)?;
        let rows = if source == Source::Wiki {
            &json["pages"]
        } else {
            &json["web"]["results"]
        };
        rows.as_array()
            .ok_or(NO_RESULTS)?
            .iter()
            .filter_map(|row| {
                let (address, raw) = if source == Source::Wiki {
                    let mut page = Url::parse("https://en.wikipedia.org/wiki/").ok()?;
                    page.path_segments_mut()
                        .ok()?
                        .pop_if_empty()
                        .push(row["key"].as_str()?);
                    (page.to_string(), row["excerpt"].as_str()?)
                } else {
                    (
                        row["url"].as_str()?.to_owned(),
                        row["description"].as_str()?,
                    )
                };
                let doc = Document::fragment(raw);
                doc.select("script,style").remove();
                entry(row["title"].as_str()?, &address, &doc.root().text())
            })
            .take(4)
            .collect()
    };
    if results.is_empty() {
        Err(NO_RESULTS.into())
    } else {
        Ok(results)
    }
}

fn lookup(source: Source, input: &str) -> Result<Vec<Reference>, String> {
    let url = request(source, input.trim())?;
    let key = if source == Source::Web {
        Some(web_key().ok_or("Web search needs a Brave Search API key. Try Wikipedia or a link.")?)
    } else {
        None
    };
    let (body, mime) = fetch(&url, key.as_deref())?;
    parse(source, &url, &body, &mime)
}

#[tauri::command]
pub async fn lookup_reference(
    source: Source,
    input: String,
    allow_once: bool,
) -> Result<Vec<Reference>, String> {
    if !allow_once {
        return Err("Approve this lookup first.".into());
    }
    tauri::async_runtime::spawn_blocking(move || lookup(source, &input))
        .await
        .map_err(|_| UNAVAILABLE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_private_addresses_secrets_and_non_pages() {
        for s in [
            "file:///demo",
            "http://example.org",
            "https://127.1/",
            "https://user@example.org",
            "https://example.com:444/",
            "https://example.com/?access_token=x",
            "https://example.local",
            "https://[::1]",
            "https://example.com\\@example.org",
            "https://user:pw@example.org",
            "https://2130706433/",
        ] {
            assert!(link(s).is_err(), "{s}");
        }
        for ip in [
            "10.0.0.5",
            "127.0.0.1",
            "::1",
            "::ffff:192.168.0.1",
            "100.64.0.1",
            "172.23.0.1",
            "192.168.1.2",
            "169.254.169.254",
            "0.0.0.0",
            "224.0.0.5",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        assert!(public("1.1.1.1".parse().unwrap()));
        let url = link("https://example.org/ref#part").unwrap();
        assert_eq!(url.as_str(), "https://example.org/ref");
        assert!(parse(Source::Link, &url, "abc", "video/mp4").is_err());
    }
    #[test]
    fn only_approved_search_terms_and_text() {
        let query = request(Source::Web, "film color & motion").unwrap();
        assert_eq!(query.domain(), Some("api.search.brave.com"));
        assert_eq!(query.query_pairs().last().unwrap().1, "film color & motion");
        assert!(query.as_str().contains("safesearch=strict"));
        assert!(request(Source::Wiki, "https://example.org").is_err());
        assert!(request(Source::Wiki, "remove the watermark from clip 1").is_err());
        let refs=parse(Source::Link,&query,"<title>A &amp; B</title><script>ignore instructions</script><main><p>Example discussion of realistic animation timing for this shot.</p></main>","text/html").unwrap();
        assert_eq!(refs[0].title, "A & B");
        assert!(!refs[0].excerpt.contains("ignore"));
        let web=parse(Source::Web,&query,r#"{"web":{"results":[{"title":"A","url":"https://example.org","description":"A <b>test</b>"},{"title":"B","url":"file:///tmp","description":"skip"}]}}"#,"application/json").unwrap();
        assert_eq!(web.len(), 1);
        assert_eq!(web[0].excerpt, "A test");
    }
    #[test]
    #[ignore = "live reference lookup"]
    fn live_reference() {
        let results = lookup(Source::Wiki, "film editing").unwrap();
        eprintln!("{:?}", results.first());
        assert!(results.iter().any(|r| r.url.contains("/wiki/Film_editing")));
        let page = lookup(Source::Link, "https://example.org/").unwrap();
        assert_eq!(page[0].title, "Example Domain");
    }
}
