use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use color_eyre::eyre::{self, Context, Result, bail};
use directories::ProjectDirs;
use reqwest::header::{CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::cdp::CHROME_USER_AGENT;
use crate::auth::storage::now_unix_secs;

const CACHE_FILE_NAME: &str = "problem_index.json";
const REST_PROBLEMS_URL: &str = "https://leetcode.com/api/problems/all/";
const GRAPHQL_URL: &str = "https://leetcode.com/graphql";
const GRAPHQL_REFERER: &str = "https://leetcode.com/problemset/";
pub const REFRESH_COOLDOWN_SECS: i64 = 600;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionInput {
    Number(u32),
    Slug(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProblemIndexCache {
    pub updated_at: i64,
    pub problems: HashMap<u32, String>,
}

/// Parses a raw `-q` / `question` CLI argument into either a LeetCode frontend question
/// number or a normalized problem title slug.
pub fn parse_question_input(raw: &str) -> Result<QuestionInput> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Question input cannot be empty");
    }

    if trimmed == "#" {
        bail!("Question number cannot be empty after '#'");
    }

    // Numeric check: optional single leading '#' followed exclusively by ASCII digits.
    let num_candidate = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !num_candidate.is_empty() && num_candidate.chars().all(|c| c.is_ascii_digit()) {
        let id: u32 = num_candidate
            .parse()
            .wrap_err_with(|| format!("Question number '{}' is out of range", trimmed))?;
        if id == 0 {
            bail!("Question number must be greater than 0");
        }
        return Ok(QuestionInput::Number(id));
    }

    // URL check: extract the path segment immediately following "/problems/".
    if let Some(idx) = trimmed.find("/problems/") {
        let after = &trimmed[idx + "/problems/".len()..];
        let segment = after
            .split(|c: char| matches!(c, '/' | '?' | '#') || c.is_ascii_whitespace())
            .next()
            .unwrap_or("");
        if segment.is_empty() {
            bail!(
                "Invalid LeetCode URL '{}': missing problem slug after '/problems/'",
                trimmed
            );
        }
        return Ok(QuestionInput::Slug(segment.to_lowercase()));
    }

    // Title / slug fallback: lowercase and join whitespace-separated words with '-'.
    let slug = trimmed
        .to_lowercase()
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    Ok(QuestionInput::Slug(slug))
}

/// Resolves the OS cache file path `<cache_dir>/problem_index.json`.
pub fn cache_file_path() -> Result<PathBuf> {
    let proj_dirs = ProjectDirs::from("com", "dvishal485", "leetcode-runner-cli")
        .ok_or_else(|| eyre::eyre!("Could not determine OS cache directory"))?;
    Ok(proj_dirs.cache_dir().join(CACHE_FILE_NAME))
}

/// Loads `problem_index.json` if present and valid. Logs a non-fatal warning to stderr
/// when the file exists but cannot be read or parsed as JSON.
pub fn load_cache(path: &Path) -> Option<ProblemIndexCache> {
    let contents = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(err) if err.kind() == ErrorKind::NotFound => return None,
        Err(err) => {
            eprintln!(
                "Warning: failed to read problem index cache at {} ({}); ignoring.",
                path.display(),
                err
            );
            return None;
        }
    };

    match serde_json::from_str::<ProblemIndexCache>(&contents) {
        Ok(cache) => Some(cache),
        Err(err) => {
            eprintln!(
                "Warning: malformed problem index cache at {} ({}); ignoring.",
                path.display(),
                err
            );
            None
        }
    }
}

/// Persists the problem index cache atomically via a sibling `.tmp` file and rename.
pub fn save_cache(path: &Path, cache: &ProblemIndexCache) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("Cache path {} has no parent directory", path.display()))?;
    std::fs::create_dir_all(parent)
        .wrap_err_with(|| format!("Failed to create cache directory {}", parent.display()))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(CACHE_FILE_NAME);
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{}.{}.{}.tmp", file_name, std::process::id(), seq));
    let serialized =
        serde_json::to_string(cache).wrap_err("Failed to serialize problem index cache")?;

    {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp_path).wrap_err_with(|| {
            format!(
                "Failed to create temporary cache file {}",
                tmp_path.display()
            )
        })?;
        file.write_all(serialized.as_bytes())?;
        file.sync_all()?;
    }

    std::fs::rename(&tmp_path, path).wrap_err_with(|| {
        let _ = std::fs::remove_file(&tmp_path);
        format!("Failed to write cache file {}", path.display())
    })?;

    Ok(())
}

/// Returns true when the local cache is absent or older than `REFRESH_COOLDOWN_SECS`.
pub fn should_refresh_cache(cache: Option<&ProblemIndexCache>, now: i64) -> bool {
    match cache {
        None => true,
        Some(c) => now.saturating_sub(c.updated_at) >= REFRESH_COOLDOWN_SECS,
    }
}

#[derive(Debug, Deserialize)]
struct RestProblemsResponse {
    stat_status_pairs: Vec<RestStatPair>,
}

#[derive(Debug, Deserialize)]
struct RestStatPair {
    stat: RestProblemStat,
}

#[derive(Debug, Deserialize)]
struct RestProblemStat {
    frontend_question_id: Option<u32>,
    #[serde(rename = "question__title_slug")]
    title_slug: Option<String>,
}

/// Parses LeetCode's `/api/problems/all/` JSON body into a `frontend_question_id -> slug` map.
pub fn parse_rest_problem_index(body: &str) -> Result<HashMap<u32, String>> {
    let parsed: RestProblemsResponse =
        serde_json::from_str(body).wrap_err("Failed to parse LeetCode REST problem index")?;

    let mut problems = HashMap::with_capacity(parsed.stat_status_pairs.len());
    for pair in parsed.stat_status_pairs {
        if let (Some(id), Some(slug)) = (pair.stat.frontend_question_id, pair.stat.title_slug) {
            if id > 0 && !slug.is_empty() {
                problems.insert(id, slug);
            }
        }
    }
    Ok(problems)
}

/// Downloads the full problem index from LeetCode's REST API, keyed by `frontend_question_id`.
pub fn fetch_problem_index_rest(
    client: &reqwest::blocking::Client,
) -> Result<HashMap<u32, String>> {
    let resp = client
        .get(REST_PROBLEMS_URL)
        .header(USER_AGENT, CHROME_USER_AGENT)
        .send()
        .wrap_err("Failed to fetch problem index from LeetCode REST API")?;

    if !resp.status().is_success() {
        bail!(
            "LeetCode REST problem index returned HTTP {}",
            resp.status()
        );
    }

    let body = resp
        .text()
        .wrap_err("Failed to read LeetCode REST problem index response")?;
    parse_rest_problem_index(&body)
}

#[derive(Debug, Deserialize)]
struct GraphqlQuestionListResponse {
    data: Option<GraphqlQuestionListData>,
}

#[derive(Debug, Deserialize)]
#[allow(non_snake_case)]
struct GraphqlQuestionListData {
    problemsetQuestionList: Option<GraphqlQuestionList>,
}

#[derive(Debug, Deserialize)]
struct GraphqlQuestionList {
    questions: Vec<GraphqlQuestionItem>,
}

#[derive(Debug, Deserialize)]
#[allow(non_snake_case)]
struct GraphqlQuestionItem {
    frontendQuestionId: String,
    titleSlug: String,
}

/// Parses LeetCode's `problemsetQuestionList` GraphQL response and returns the `titleSlug`
/// matching `frontendQuestionId == number.to_string()` exactly.
pub fn parse_graphql_question_list_response(body: &str, number: u32) -> Result<Option<String>> {
    let parsed: GraphqlQuestionListResponse =
        serde_json::from_str(body).wrap_err("Failed to parse GraphQL questionList response")?;

    let Some(questions) = parsed
        .data
        .and_then(|d| d.problemsetQuestionList)
        .map(|l| l.questions)
    else {
        bail!("LeetCode GraphQL questionList response missing data");
    };

    let target = number.to_string();
    Ok(questions
        .into_iter()
        .find(|q| q.frontendQuestionId.trim() == target)
        .map(|q| q.titleSlug))
}

/// Looks up a single question number via LeetCode's GraphQL `questionList` endpoint,
/// filtering client-side for an exact `questionFrontendId` match.
pub fn lookup_number_graphql(
    client: &reqwest::blocking::Client,
    number: u32,
) -> Result<Option<String>> {
    let payload = json!({
        "query": "query problemsetQuestionList($categorySlug: String, $limit: Int, $skip: Int, $filters: QuestionListFilterInput) { problemsetQuestionList: questionList(categorySlug: $categorySlug, limit: $limit, skip: $skip, filters: $filters) { questions: data { frontendQuestionId: questionFrontendId titleSlug } } }",
        "variables": {
            "categorySlug": "",
            "skip": 0,
            "limit": 20,
            "filters": { "searchKeywords": number.to_string() }
        }
    });

    let resp = client
        .post(GRAPHQL_URL)
        .header(USER_AGENT, CHROME_USER_AGENT)
        .header(ORIGIN, "https://leetcode.com")
        .header(REFERER, GRAPHQL_REFERER)
        .header(CONTENT_TYPE, "application/json")
        .json(&payload)
        .send()
        .wrap_err("Failed to reach LeetCode GraphQL API")?;

    if !resp.status().is_success() {
        bail!(
            "LeetCode GraphQL questionList returned HTTP {}",
            resp.status()
        );
    }

    let body = resp
        .text()
        .wrap_err("Failed to read LeetCode GraphQL questionList response")?;
    parse_graphql_question_list_response(&body, number)
}

/// Resolves a CLI question input (number, `#number`, title, slug, or URL) to a `titleSlug`
/// using the hybrid local cache + REST index + GraphQL fallback pipeline.
pub fn resolve_question_to_slug(
    client: &reqwest::blocking::Client,
    raw_input: &str,
) -> Result<String> {
    let cache_path = match cache_file_path() {
        Ok(p) => Some(p),
        Err(err) => {
            eprintln!("Warning: {} — proceeding without problem index cache.", err);
            None
        }
    };

    resolve_question_to_slug_with(
        raw_input,
        cache_path.as_deref(),
        now_unix_secs(),
        || fetch_problem_index_rest(client),
        |num| lookup_number_graphql(client, num),
    )
}

fn resolve_question_to_slug_with<FRest, FGql>(
    raw_input: &str,
    cache_path: Option<&Path>,
    now: i64,
    fetch_rest: FRest,
    lookup_graphql: FGql,
) -> Result<String>
where
    FRest: FnOnce() -> Result<HashMap<u32, String>>,
    FGql: FnOnce(u32) -> Result<Option<String>>,
{
    let number = match parse_question_input(raw_input)? {
        QuestionInput::Slug(slug) => return Ok(slug),
        QuestionInput::Number(n) => n,
    };

    // Step 1: Local cache hit.
    let mut cache = cache_path.and_then(load_cache);
    if let Some(slug) = cache.as_ref().and_then(|c| c.problems.get(&number)) {
        return Ok(slug.clone());
    }

    // Step 2: Refresh from REST index when missing or outside cooldown.
    let mut rest_err = None;
    if should_refresh_cache(cache.as_ref(), now) {
        match fetch_rest() {
            Ok(problems) => {
                let fresh = ProblemIndexCache {
                    updated_at: now,
                    problems,
                };
                if let Some(path) = cache_path {
                    if let Err(err) = save_cache(path, &fresh) {
                        eprintln!(
                            "Warning: failed to save problem index cache at {} ({}); continuing.",
                            path.display(),
                            err
                        );
                    }
                }
                cache = Some(fresh);
                if let Some(slug) = cache.as_ref().and_then(|c| c.problems.get(&number)) {
                    return Ok(slug.clone());
                }
            }
            Err(err) => {
                rest_err = Some(err);
            }
        }
    }

    // Step 3: GraphQL fallback for REST failures, cooldown misses, or newly published problems.
    match lookup_graphql(number) {
        Ok(Some(slug)) => {
            let mut updated = cache.unwrap_or(ProblemIndexCache {
                updated_at: 0,
                problems: HashMap::new(),
            });
            updated.problems.insert(number, slug.clone());
            if let Some(path) = cache_path {
                if let Err(err) = save_cache(path, &updated) {
                    eprintln!(
                        "Warning: failed to update problem index cache at {} ({}); continuing.",
                        path.display(),
                        err
                    );
                }
            }
            Ok(slug)
        }
        Ok(None) => bail!("LeetCode question #{} not found", number),
        Err(gql_err) => match rest_err {
            Some(r_err) => bail!(
                "Failed to resolve LeetCode question #{}: REST index failed ({}); GraphQL fallback failed ({})",
                number,
                r_err,
                gql_err
            ),
            None => Err(gql_err).wrap_err_with(|| {
                format!(
                    "Failed to resolve LeetCode question #{} via GraphQL",
                    number
                )
            }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lc_runner_qres_test_{}_{}_{}",
            label,
            std::process::id(),
            seq
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_question_input_numbers() {
        assert_eq!(
            parse_question_input("875").unwrap(),
            QuestionInput::Number(875)
        );
        assert_eq!(
            parse_question_input("#875").unwrap(),
            QuestionInput::Number(875)
        );
        assert_eq!(
            parse_question_input("001").unwrap(),
            QuestionInput::Number(1)
        );
        assert_eq!(
            parse_question_input(" 42 ").unwrap(),
            QuestionInput::Number(42)
        );
        assert_eq!(
            parse_question_input(" #1 ").unwrap(),
            QuestionInput::Number(1)
        );
    }

    #[test]
    fn parse_question_input_rejects_invalid_and_zero() {
        assert!(parse_question_input("0").is_err());
        assert!(parse_question_input("#0").is_err());
        assert!(parse_question_input("000").is_err());
        assert!(parse_question_input("").is_err());
        assert!(parse_question_input("   ").is_err());
        assert!(parse_question_input("#").is_err());
        assert!(parse_question_input("999999999999999999999").is_err());
        assert!(parse_question_input("https://leetcode.com/problems/").is_err());
        assert!(parse_question_input("https://leetcode.com/problems/?envType=study-plan").is_err());
    }

    #[test]
    fn parse_question_input_slugs_titles_and_urls() {
        assert_eq!(
            parse_question_input("3sum").unwrap(),
            QuestionInput::Slug("3sum".to_string())
        );
        assert_eq!(
            parse_question_input("4sum").unwrap(),
            QuestionInput::Slug("4sum".to_string())
        );
        assert_eq!(
            parse_question_input("132-pattern").unwrap(),
            QuestionInput::Slug("132-pattern".to_string())
        );
        assert_eq!(
            parse_question_input("koko-eating-bananas").unwrap(),
            QuestionInput::Slug("koko-eating-bananas".to_string())
        );
        assert_eq!(
            parse_question_input("Two Sum").unwrap(),
            QuestionInput::Slug("two-sum".to_string())
        );
        assert_eq!(
            parse_question_input("  Two   Sum  ").unwrap(),
            QuestionInput::Slug("two-sum".to_string())
        );
        assert_eq!(
            parse_question_input(
                "https://leetcode.com/problems/koko-eating-bananas/description/?envType=study-plan"
            )
            .unwrap(),
            QuestionInput::Slug("koko-eating-bananas".to_string())
        );
        assert_eq!(
            parse_question_input("https://leetcode.com/problems/Two-Sum?foo=bar").unwrap(),
            QuestionInput::Slug("two-sum".to_string())
        );
        assert_eq!(
            parse_question_input("https://leetcode.com/problems/two-sum#description").unwrap(),
            QuestionInput::Slug("two-sum".to_string())
        );
    }

    #[test]
    fn cache_round_trip_and_malformed_json() {
        let root = temp_dir("cache_roundtrip");
        let path = root.join("nested").join("problem_index.json");

        // Missing file -> None
        assert!(load_cache(&path).is_none());

        let mut problems = HashMap::new();
        problems.insert(1, "two-sum".to_string());
        problems.insert(875, "koko-eating-bananas".to_string());
        let cache = ProblemIndexCache {
            updated_at: 1_765_600_000,
            problems,
        };

        save_cache(&path, &cache).unwrap();
        let loaded = load_cache(&path).unwrap();
        assert_eq!(loaded, cache);

        // Malformed JSON -> None without panic
        std::fs::write(&path, "{ invalid json !!!").unwrap();
        assert!(load_cache(&path).is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cooldown_threshold_check() {
        let cache = ProblemIndexCache {
            updated_at: 1_000,
            problems: HashMap::new(),
        };

        assert!(should_refresh_cache(None, 1_000));
        assert!(!should_refresh_cache(Some(&cache), 1_000));
        assert!(!should_refresh_cache(Some(&cache), 1_599));
        assert!(should_refresh_cache(Some(&cache), 1_600));
        assert!(should_refresh_cache(Some(&cache), 2_000));
    }

    #[test]
    fn graphql_exact_match_parsing() {
        let payload = r#"{
            "data": {
                "problemsetQuestionList": {
                    "questions": [
                        { "frontendQuestionId": "10", "titleSlug": "regular-expression-matching" },
                        { "frontendQuestionId": "11", "titleSlug": "container-with-most-water" },
                        { "frontendQuestionId": "1", "titleSlug": "two-sum" },
                        { "frontendQuestionId": "101", "titleSlug": "symmetric-tree" }
                    ]
                }
            }
        }"#;

        assert_eq!(
            parse_graphql_question_list_response(payload, 1).unwrap(),
            Some("two-sum".to_string())
        );
        assert_eq!(
            parse_graphql_question_list_response(payload, 10).unwrap(),
            Some("regular-expression-matching".to_string())
        );
        assert_eq!(
            parse_graphql_question_list_response(payload, 2).unwrap(),
            None
        );
    }

    #[test]
    fn rest_index_parsing() {
        let payload = r#"{
            "user_name": "",
            "num_total": 2,
            "stat_status_pairs": [
                { "stat": { "question_id": 1, "frontend_question_id": 1, "question__title_slug": "two-sum" } },
                { "stat": { "question_id": 900, "frontend_question_id": 875, "question__title_slug": "koko-eating-bananas" } },
                { "stat": { "question_id": 999, "frontend_question_id": null, "question__title_slug": "hidden" } }
            ]
        }"#;

        let map = parse_rest_problem_index(payload).unwrap();
        assert_eq!(map.get(&1).map(String::as_str), Some("two-sum"));
        assert_eq!(
            map.get(&875).map(String::as_str),
            Some("koko-eating-bananas")
        );
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn hybrid_pipeline_cache_rest_cooldown_and_graphql_fallback() {
        let root = temp_dir("pipeline");
        let cache_path = root.join("problem_index.json");

        // 1. Cold cache miss -> fetches REST, populates cache, resolves 875.
        let mut rest_called = false;
        let mut gql_called = false;
        let slug = resolve_question_to_slug_with(
            "875",
            Some(&cache_path),
            1_000,
            || {
                rest_called = true;
                let mut m = HashMap::new();
                m.insert(875, "koko-eating-bananas".to_string());
                Ok(m)
            },
            |_| {
                gql_called = true;
                Ok(None)
            },
        )
        .unwrap();
        assert_eq!(slug, "koko-eating-bananas");
        assert!(rest_called);
        assert!(!gql_called);
        assert!(load_cache(&cache_path).is_some());

        // 2. Cache hit -> neither REST nor GraphQL called.
        let slug = resolve_question_to_slug_with(
            "#875",
            Some(&cache_path),
            1_050,
            || panic!("REST should not be called on cache hit"),
            |_| panic!("GraphQL should not be called on cache hit"),
        )
        .unwrap();
        assert_eq!(slug, "koko-eating-bananas");

        // 3. Cache miss within cooldown -> skips REST, calls GraphQL, upserts into cache.
        let mut gql_num = None;
        let slug = resolve_question_to_slug_with(
            "1",
            Some(&cache_path),
            1_100,
            || panic!("REST should not be called during cooldown"),
            |num| {
                gql_num = Some(num);
                Ok(Some("two-sum".to_string()))
            },
        )
        .unwrap();
        assert_eq!(gql_num, Some(1));
        assert_eq!(slug, "two-sum");
        let cached = load_cache(&cache_path).unwrap();
        assert_eq!(cached.problems.get(&1).map(String::as_str), Some("two-sum"));
        assert_eq!(
            cached.problems.get(&875).map(String::as_str),
            Some("koko-eating-bananas")
        );

        // 4. Not found on cooldown -> skips REST, GraphQL returns None -> clear error.
        let err = resolve_question_to_slug_with(
            "999999",
            Some(&cache_path),
            1_200,
            || panic!("REST should not be called during cooldown"),
            |_| Ok(None),
        )
        .unwrap_err();
        assert!(
            err.to_string()
                .contains("LeetCode question #999999 not found")
        );

        // 5. REST fails on cold/expired cache -> GraphQL succeeds and writes cache with updated_at = 0.
        let cold_path = root.join("cold_problem_index.json");
        let slug = resolve_question_to_slug_with(
            "42",
            Some(&cold_path),
            2_000,
            || bail!("HTTP 403 Forbidden"),
            |num| {
                assert_eq!(num, 42);
                Ok(Some("trapping-rain-water".to_string()))
            },
        )
        .unwrap();
        assert_eq!(slug, "trapping-rain-water");
        let cold_cached = load_cache(&cold_path).unwrap();
        assert_eq!(cold_cached.updated_at, 0);
        assert_eq!(
            cold_cached.problems.get(&42).map(String::as_str),
            Some("trapping-rain-water")
        );

        // 6. Both REST and GraphQL fail -> error mentions both failures.
        let err = resolve_question_to_slug_with(
            "43",
            Some(&cold_path),
            2_000,
            || bail!("REST down"),
            |_| bail!("GraphQL down"),
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("REST down"));
        assert!(msg.contains("GraphQL down"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
