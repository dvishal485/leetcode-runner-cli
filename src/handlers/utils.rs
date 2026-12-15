use std::fmt;

use super::execution::*;
use super::submission::*;
use color_eyre::owo_colors::OwoColorize;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum SubmissionResult {
    Success(SubmitCorrect),
    CompileError(SubmitCompileError),
    RuntimeError(SubmitRuntimeError),
    Wrong(SubmitWrong),
    LimitExceeded(SubmitLimitExceeded),
    PendingResult(PendingResult),
    Unknown(Unknown),
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum ExecutionResult {
    Success(Box<Success>),
    CompileError(CompileError),
    RuntimeError(RuntimeError),
    LimitExceeded(Box<LimitExceeded>),
    WrongTestcase(WrongTestcase),
    PendingResult(PendingResult),
    Unknown(Unknown),
}

#[derive(Debug, PartialEq)]
pub enum PendingState {
    Pending,
    Started,
    Success,
    Unknown,
}

#[derive(Debug, Deserialize)]
#[allow(non_snake_case, dead_code)]
pub struct Question {
    pub questionId: String,
    pub questionTitle: String,
    pub exampleTestcaseList: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct PendingResult {
    pub(crate) state: String,
}

#[derive(Debug, Deserialize)]
pub struct Unknown {}

impl fmt::Display for SubmissionResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SubmissionResult::Success(inner) => write!(f, "{}", inner),
            SubmissionResult::CompileError(inner) => write!(f, "{}", inner),
            SubmissionResult::RuntimeError(inner) => write!(f, "{}", inner),
            SubmissionResult::Wrong(inner) => write!(f, "{}", inner),
            SubmissionResult::LimitExceeded(inner) => write!(f, "{}", inner),
            SubmissionResult::PendingResult(inner) => write!(f, "{}", inner),
            SubmissionResult::Unknown(_) => write!(f, "Unknown"),
        }
    }
}

impl PendingResult {
    pub fn state(&self) -> PendingState {
        match self.state.as_str() {
            "PENDING" => PendingState::Pending,
            "STARTED" => PendingState::Started,
            "SUCCESS" => PendingState::Success,
            other => {
                println!(
                    "Unknown state : {}\nKindly inform about this to the developer",
                    other.cyan().bold()
                );
                PendingState::Unknown
            }
        }
    }
}

impl std::fmt::Display for PendingResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}\n\nState : {:?}",
            "Pending Result!".yellow().bold(),
            self.state()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{SubmissionResult, SubmitWrong};

    #[test]
    fn parses_submission_with_more_than_255_testcases() {
        let response = r#"{
            "status_code": 11,
            "lang": "cpp",
            "run_success": true,
            "status_runtime": "N/A",
            "memory": 8392000,
            "question_id": "3",
            "elapsed_time": 49,
            "compare_result": "1110000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
            "code_output": "0",
            "std_output": "",
            "last_testcase": "\"S\"",
            "expected_output": "1",
            "task_finish_time": 1797237532724,
            "total_correct": 4,
            "total_testcases": 1036,
            "submission_id": "2216722124",
            "status_msg": "Wrong Answer",
            "state": "SUCCESS",
            "input": "\"S\""
        }"#;

        match serde_json::from_str::<SubmissionResult>(response).unwrap() {
            SubmissionResult::Wrong(SubmitWrong {
                total_correct,
                total_testcases,
                ..
            }) => {
                assert_eq!(total_correct, 4);
                assert_eq!(total_testcases, 1036);
            }
            other => panic!("Expected wrong-answer result, got {other:?}"),
        }
    }
}
