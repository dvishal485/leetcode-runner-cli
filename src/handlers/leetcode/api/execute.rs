use crate::handlers::{leetcode::*, utils::ExecutionResult};

use color_eyre::eyre::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::Path;

const TESTCASE_HEADER_PREFIX: &str = concat!("# ", env!("CARGO_PKG_NAME"), " testcase: ");
const AUTHENTICATION_ERROR: &str = concat!(
    "Failed to parse JSON from LeetCode, Try again after sometime or run `",
    env!("CARGO_PKG_NAME"),
    " auth --login`"
);

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct TestcaseIdentifier {
    question_id: Option<String>,
    title_slug: Option<String>,
}

impl TestcaseIdentifier {
    fn matches(&self, question_id: &str, title_slug: &str) -> bool {
        let identifier_question_id = self.question_id.as_deref().filter(|id| !id.is_empty());
        let identifier_title_slug = self.title_slug.as_deref().filter(|slug| !slug.is_empty());

        (identifier_question_id.is_some() || identifier_title_slug.is_some())
            && identifier_question_id.is_none_or(|id| id == question_id)
            && identifier_title_slug.is_none_or(|slug| slug == title_slug)
    }
}

fn read_testcase_file(contents: &str) -> (Option<TestcaseIdentifier>, &str) {
    let Some((header, testcases)) = contents.split_once('\n') else {
        return (None, contents);
    };
    let Some(identifier) = header
        .strip_suffix('\r')
        .unwrap_or(header)
        .strip_prefix(TESTCASE_HEADER_PREFIX)
        .and_then(|json| serde_json::from_str::<TestcaseIdentifier>(json).ok())
        .filter(|identifier| {
            identifier
                .question_id
                .as_deref()
                .is_some_and(|id| !id.is_empty())
                || identifier
                    .title_slug
                    .as_deref()
                    .is_some_and(|slug| !slug.is_empty())
        })
    else {
        return (None, contents);
    };
    (Some(identifier), testcases)
}

fn testcase_file_belongs_to_question(
    path: &Path,
    question_id: &str,
    title_slug: &str,
) -> Result<bool> {
    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let (identifier, _) = read_testcase_file(&contents);
    Ok(identifier.is_some_and(|identifier| identifier.matches(question_id, title_slug)))
}

fn write_default_testcases(
    path: &Path,
    question_id: &str,
    title_slug: &str,
    testcases: &str,
) -> Result<()> {
    let identifier = TestcaseIdentifier {
        question_id: Some(question_id.to_string()),
        title_slug: Some(title_slug.to_string()),
    };
    let header = serde_json::to_string(&identifier)?;
    std::fs::write(
        path,
        format!("{TESTCASE_HEADER_PREFIX}{header}\n{testcases}"),
    )?;
    println!("Wrote default testcases to {}", path.display());
    Ok(())
}

fn load_testcases(
    path: &Path,
    force_download: bool,
    is_default_file: bool,
    question_id: &str,
    title_slug: &str,
    default_testcases: &str,
) -> Result<String> {
    if force_download || !path.exists() {
        write_default_testcases(path, question_id, title_slug, default_testcases)?;
        return Ok(default_testcases.to_string());
    }

    let contents = std::fs::read_to_string(path)?;
    let (identifier, testcases) = read_testcase_file(&contents);
    match identifier {
        Some(identifier) if identifier.matches(question_id, title_slug) => {
            Ok(testcases.to_string())
        }
        Some(_) => {
            write_default_testcases(path, question_id, title_slug, default_testcases)?;
            Ok(default_testcases.to_string())
        }
        None if is_default_file => {
            write_default_testcases(path, question_id, title_slug, default_testcases)?;
            Ok(default_testcases.to_string())
        }
        None => Ok(contents),
    }
}

impl LeetCode<Authorized> {
    pub(crate) fn testcase_file_belongs_to_question(
        &self,
        path: &Path,
        question_id: &str,
        title_slug: &str,
    ) -> Result<bool> {
        testcase_file_belongs_to_question(path, question_id, title_slug)
    }

    pub fn execute_with_testcase_file(
        &self,
        codefile: &CodeFile,
        testcase_file: &Path,
        force_download: bool,
        is_default_testcase_file: bool,
    ) -> Result<ExecutionResult> {
        let question_title = codefile.question_title.clone();
        let ques = self.question_metadata(&question_title)?;
        let default_testcases = ques.exampleTestcaseList.join("\n");
        let data_input = load_testcases(
            testcase_file,
            force_download,
            is_default_testcase_file,
            &ques.questionId,
            &question_title,
            &default_testcases,
        )?;
        let question_id = ques.questionId;

        self._execute(
            codefile.language.to_string(),
            question_id,
            question_title,
            codefile.code.clone(),
            data_input,
        )
    }

    pub(crate) fn _execute(
        &self,
        lang: String,
        question_id: String,
        question_title: String,
        typed_code: String,
        data_input: String,
    ) -> Result<ExecutionResult> {
        let url = format!(
            "https://leetcode.com/problems/{}/interpret_solution/",
            question_title
        );

        let testcase = TestCaseExec {
            lang,
            question_id,
            question_title,
            typed_code,
            data_input,
        };

        let data: InterpretID = self.send_post_json_parsed_with_rate_limit_retry(
            &url,
            &testcase,
            || AUTHENTICATION_ERROR,
            Some(RateLimitedOperation::RunningTestcases),
        )?;

        let interpret_id = data.interpret_id;

        println!("Executing testcases...");
        let mut last_state = PendingState::Unknown;
        loop {
            let url = format!("https://leetcode.com/submissions/detail/{interpret_id}/check/");
            // std::thread::sleep(std::time::Duration::from_secs(7));
            let data = self
                .send_request(|client| client.get(&url))?
                .json::<ExecutionResult>()
                .wrap_err(AUTHENTICATION_ERROR)?;

            match data {
                ExecutionResult::PendingResult(data) => {
                    let curr_state = data.state();
                    match curr_state {
                        PendingState::Pending => {
                            if last_state != PendingState::Pending {
                                println!("Status : Evaluation Pending");
                            }
                        }

                        PendingState::Started => {
                            if last_state != PendingState::Started {
                                println!("Status : Execution Started");
                            }
                        }
                        PendingState::Success => {
                            bail!(
                                "our code was executed successfully but we failed to parse result\nCheck on leetcode manually"
                            );
                        }
                        PendingState::Unknown => {
                            bail!(
                                "Status : {}\nKindly report this state to developer",
                                data.state.as_str()
                            );
                        }
                    };
                    last_state = curr_state;
                }
                not_pending_data => return Ok(not_pending_data),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "{}-testcases-{}-{}",
                env!("CARGO_PKG_NAME"),
                std::process::id(),
                NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn downloaded_testcases_are_identified_and_reused() {
        let temp_dir = TempDir::new();
        let path = temp_dir.0.join("testcase.txt");
        let first = "[1]\n2";
        let refreshed = "[3]\n4";

        assert_eq!(
            load_testcases(&path, false, false, "42", "example-question", first).unwrap(),
            first
        );
        assert_eq!(
            load_testcases(&path, false, false, "42", "example-question", refreshed).unwrap(),
            first
        );

        let contents = std::fs::read_to_string(path).unwrap();
        let (identifier, testcases) = read_testcase_file(&contents);
        assert!(identifier.unwrap().matches("42", "example-question"));
        assert_eq!(testcases, first);
    }

    #[test]
    fn custom_testcases_without_identifier_are_not_rewritten() {
        let temp_dir = TempDir::new();
        let path = temp_dir.0.join("custom.txt");
        let custom = "[5]\n6";
        std::fs::write(&path, custom).unwrap();

        assert_eq!(
            load_testcases(&path, false, false, "42", "example-question", "[1]\n2").unwrap(),
            custom
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), custom);
    }

    #[test]
    fn default_testcase_file_without_identifier_is_refetched() {
        let temp_dir = TempDir::new();
        let path = temp_dir.0.join("testcase.txt");
        std::fs::write(&path, "[5]\n6").unwrap();
        let downloaded = "[1]\n2";

        assert_eq!(
            load_testcases(&path, false, true, "42", "example-question", downloaded).unwrap(),
            downloaded
        );

        let contents = std::fs::read_to_string(path).unwrap();
        let (identifier, testcases) = read_testcase_file(&contents);
        assert!(identifier.unwrap().matches("42", "example-question"));
        assert_eq!(testcases, downloaded);
    }

    #[test]
    fn testcase_identifier_can_match_by_slug_alone() {
        let contents =
            format!("{TESTCASE_HEADER_PREFIX}{{\"titleSlug\":\"example-question\"}}\n[1]");
        let (identifier, testcases) = read_testcase_file(&contents);

        assert!(identifier.unwrap().matches("42", "example-question"));
        assert_eq!(testcases, "[1]");
    }

    #[test]
    fn testcase_file_belongs_only_to_the_matching_question() {
        let temp_dir = TempDir::new();
        let path = temp_dir.0.join("testcase.txt");

        assert!(!testcase_file_belongs_to_question(&path, "42", "example-question").unwrap());
        std::fs::write(&path, "[1]\n2").unwrap();
        assert!(!testcase_file_belongs_to_question(&path, "42", "example-question").unwrap());
        write_default_testcases(&path, "42", "example-question", "[1]\n2").unwrap();
        assert!(testcase_file_belongs_to_question(&path, "42", "example-question").unwrap());
        assert!(!testcase_file_belongs_to_question(&path, "7", "other-question").unwrap());
    }

    #[test]
    fn missing_or_forced_testcase_file_is_written_with_question_identifier() {
        let temp_dir = TempDir::new();
        let path = temp_dir.0.join("testcase.txt");
        let first = "[1]\n2";
        let refreshed = "[3]\n4";

        assert_eq!(
            load_testcases(&path, false, false, "42", "example-question", first).unwrap(),
            first
        );
        assert_eq!(
            load_testcases(&path, true, false, "42", "example-question", refreshed).unwrap(),
            refreshed
        );
        let contents = std::fs::read_to_string(path).unwrap();
        let (identifier, testcases) = read_testcase_file(&contents);
        assert!(identifier.unwrap().matches("42", "example-question"));
        assert_eq!(testcases, refreshed);
    }

    #[test]
    fn testcase_file_with_another_question_identifier_is_refreshed() {
        let temp_dir = TempDir::new();
        let path = temp_dir.0.join("testcase.txt");
        write_default_testcases(&path, "7", "other-question", "[1]").unwrap();

        assert_eq!(
            load_testcases(&path, false, true, "42", "example-question", "[2]").unwrap(),
            "[2]"
        );
        let contents = std::fs::read_to_string(path).unwrap();
        let (identifier, testcases) = read_testcase_file(&contents);
        assert!(identifier.unwrap().matches("42", "example-question"));
        assert_eq!(testcases, "[2]");
    }
}
