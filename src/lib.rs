// ========================================================
//  trending_core — Rust extension module
//  Fetches + parses GitHub trending pages concurrently,
//  hands structured records back to Python via PyO3.
// ========================================================

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use reqwest::header::{HeaderMap, HeaderValue, USER_AGENT};
use scraper::{Html, Selector};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::Semaphore;

const USER_AGENT_STRING: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
     AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// One parsed repo card from a trending page.
struct RepoEntry {
    rank: usize,
    period: String,
    language_filter: String,
    owner: String,
    repo_name: String,
    description: String,
    language: String,
    total_stars: i64,
    total_forks: i64,
    stars_period: String,
    repo_url: String,
}

/// Parse one trending page's HTML into repo entries.
/// Selectors match the original BeautifulSoup version 1:1.
fn parse_trending_html(html: &str, period: &str, language_filter: &str) -> Vec<RepoEntry> {
    let document = Html::parse_document(html);

    let card_sel = Selector::parse("article.Box-row").unwrap();
    let name_sel = Selector::parse("h2 a").unwrap();
    let desc_sel = Selector::parse("p").unwrap();
    let lang_sel = Selector::parse("[itemprop=programmingLanguage]").unwrap();
    let muted_sel = Selector::parse("a.Link--muted").unwrap();
    let stars_period_sel = Selector::parse("span.d-inline-block.float-sm-right").unwrap();

    let mut results = Vec::new();

    for (i, card) in document.select(&card_sel).enumerate() {
        let name_tag = match card.select(&name_sel).next() {
            Some(t) => t,
            None => continue,
        };

        let full_name: String = name_tag.text().collect::<String>().split_whitespace().collect();
        let mut parts = full_name.splitn(2, '/');
        let owner = parts.next().unwrap_or("").to_string();
        let repo_name = parts.next().unwrap_or("").to_string();

        let description = card
            .select(&desc_sel)
            .next()
            .map(|d| d.text().collect::<String>().trim().to_string())
            .unwrap_or_default();

        let language = card
            .select(&lang_sel)
            .next()
            .map(|l| l.text().collect::<String>().trim().to_string())
            .unwrap_or_else(|| "Unknown".to_string());

        let muted_links: Vec<_> = card.select(&muted_sel).collect();
        let total_stars = muted_links
            .get(0)
            .map(|l| l.text().collect::<String>().trim().replace(',', ""))
            .unwrap_or_else(|| "0".to_string())
            .parse::<i64>()
            .unwrap_or(0);
        let total_forks = muted_links
            .get(1)
            .map(|l| l.text().collect::<String>().trim().replace(',', ""))
            .unwrap_or_else(|| "0".to_string())
            .parse::<i64>()
            .unwrap_or(0);

        let stars_period = card
            .select(&stars_period_sel)
            .next()
            .map(|s| {
                s.text()
                    .collect::<String>()
                    .replace(',', "")
                    .replace("stars today", "")
                    .replace("stars this week", "")
                    .replace("stars this month", "")
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();

        let repo_url = name_tag
            .value()
            .attr("href")
            .map(|h| format!("https://github.com{}", h))
            .unwrap_or_default();

        results.push(RepoEntry {
            rank: i + 1,
            period: period.to_string(),
            language_filter: language_filter.to_string(),
            owner,
            repo_name,
            description,
            language,
            total_stars,
            total_forks,
            stars_period,
            repo_url,
        });
    }

    results
}

/// Fetch one (period, language) page. Returns None on network/HTTP failure
/// so one bad page can't take down the whole batch.
async fn fetch_one(
    client: &reqwest::Client,
    period: &str,
    language: &str,
    sem: Arc<Semaphore>,
) -> Option<(String, String, String)> {
    let _permit = sem.acquire().await.ok()?;

    let url = if language.is_empty() {
        format!("https://github.com/trending?since={}", period)
    } else {
        format!("https://github.com/trending/{}?since={}", language, period)
    };

    let resp = match client.get(&url).send().await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[warn] request failed for {}: {}", url, e);
            return None;
        }
    };

    if !resp.status().is_success() {
        eprintln!("[warn] non-200 ({}) for {}", resp.status(), url);
        return None;
    }

    let body = resp.text().await.ok()?;
    Some((body, period.to_string(), language.to_string()))
}

/// Fetch + parse every (period x language) combination concurrently,
/// bounded by max_concurrent in-flight requests, and return the
/// combined records as a list of Python dicts.
#[pyfunction]
fn scrape_trending_batch<'py>(
    py: Python<'py>,
    periods: Vec<String>,
    languages: Vec<String>,
    max_concurrent: usize,
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    // Release the GIL while we're doing network + parsing work in Rust —
    // this is the actual point of moving this off the Python side.
    let entries: Vec<RepoEntry> = py.allow_threads(|| -> Result<Vec<RepoEntry>, String> {
        let rt = Runtime::new().map_err(|e| e.to_string())?;

        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(USER_AGENT_STRING));

        let client = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;

        let sem = Arc::new(Semaphore::new(max_concurrent.max(1)));

        Ok(rt.block_on(async {
            let mut tasks = Vec::new();
            for period in &periods {
                for language in &languages {
                    let client = client.clone();
                    let period = period.clone();
                    let language = language.clone();
                    let sem = sem.clone();
                    tasks.push(tokio::spawn(async move {
                        fetch_one(&client, &period, &language, sem).await
                    }));
                }
            }

            let mut out = Vec::new();
            for task in tasks {
                if let Ok(Some((html, period, language))) = task.await {
                    out.extend(parse_trending_html(&html, &period, &language));
                }
            }
            out
        }))
    })
    .map_err(PyRuntimeError::new_err)?;

    let mut records = Vec::with_capacity(entries.len());
    for entry in entries {
        let dict = PyDict::new_bound(py);
        dict.set_item("rank", entry.rank)?;
        dict.set_item("period", entry.period)?;
        dict.set_item("language_filter", entry.language_filter)?;
        dict.set_item("owner", entry.owner)?;
        dict.set_item("repo_name", entry.repo_name)?;
        dict.set_item("description", entry.description)?;
        dict.set_item("language", entry.language)?;
        dict.set_item("total_stars", entry.total_stars)?;
        dict.set_item("total_forks", entry.total_forks)?;
        dict.set_item("stars_period", entry.stars_period)?;
        dict.set_item("repo_url", entry.repo_url)?;
        records.push(dict);
    }

    Ok(records)
}

#[pymodule]
fn trending_core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(scrape_trending_batch, m)?)?;
    Ok(())
}
