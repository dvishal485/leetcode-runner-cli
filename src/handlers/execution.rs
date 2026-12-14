use std::fmt;

use color_eyre::owo_colors::{OwoColorize, Style};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct Success {
    pub status_code: u8,
    pub lang: String,
    pub run_success: bool,
    pub status_runtime: String,
    pub memory: u64,
    pub code_answer: Vec<String>,
    pub code_output: Vec<String>,
    #[serde(rename = "std_output_list")]
    pub std_output: Vec<String>,
    pub elapsed_time: u64,
    pub task_finish_time: u64,
    pub expected_status_code: u8,
    pub expected_lang: String,
    pub expected_run_success: bool,
    pub expected_status_runtime: String,
    pub expected_memory: u64,
    pub expected_code_answer: Vec<String>,
    pub expected_code_output: Vec<String>,
    #[serde(rename = "expected_std_output_list")]
    pub expected_std_output: Vec<String>,
    pub expected_elapsed_time: u64,
    pub expected_task_finish_time: u64,
    pub correct_answer: bool,
    pub compare_result: String,
    pub total_correct: usize,
    pub total_testcases: usize,
    pub status_memory: String,
    pub submission_id: String,
    pub status_msg: String,
    pub state: String,
    #[serde(default)]
    pub runtime_error: Option<String>,
    #[serde(default)]
    pub full_runtime_error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct CompileError {
    pub compile_error: String,
    pub full_compile_error: String,
    #[serde(rename = "std_output_list")]
    pub std_output: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct RuntimeError {
    pub runtime_error: String,
    pub full_runtime_error: String,
    #[serde(rename = "std_output_list")]
    pub std_output: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct WrongTestcase {
    pub invalid_testcase: bool,
    pub runtime_error: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct LimitExceeded {
    pub status_code: u8,
    pub lang: String,
    pub run_success: bool,
    pub status_runtime: String,
    pub memory: u64,
    pub code_answer: Vec<String>,
    pub code_output: Vec<String>,
    #[serde(rename = "std_output_list")]
    pub std_output: Vec<String>,
    pub elapsed_time: u64,
    pub task_finish_time: u64,
    pub total_correct: Option<u8>,
    pub total_testcases: Option<u8>,
    pub status_memory: String,
    pub submission_id: String,
    pub status_msg: String,
    pub state: String,
}

impl fmt::Display for WrongTestcase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seperator = "-------------------------------";
        write!(
            f,
            "{}\n{}\n{}",
            if self.invalid_testcase {
                "Invalid Testcase!"
            } else {
                "Unknown Error!"
            }
            .red()
            .bold(),
            seperator.yellow(),
            self.runtime_error
        )
    }
}
impl fmt::Display for LimitExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seperator = "-------------------------------";
        write!(
            f,
            "{}\n{}\nTime Elapsed : {}\nMemory : {}",
            self.status_msg.red().bold(),
            seperator.yellow(),
            self.elapsed_time,
            self.memory
        )
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seperator = "-------------------------------";
        write!(
            f,
            "{}\n{}\nError Message : {}\n\nFull error message :\n{}",
            "Compilation Error!".red().bold(),
            seperator.yellow(),
            self.compile_error,
            self.full_compile_error
        )
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seperator = "-------------------------------";
        write!(
            f,
            "{}\nTestcase {} failed during execution!\n{sep}\n{}\n{}\n\n{}\n{}\n{sep}\n{}\n{:?}",
            "Runtime Error!".red().bold(),
            self.std_output.len().red(),
            "Error Message :".yellow(),
            self.runtime_error,
            "Full error message :".yellow(),
            self.full_runtime_error,
            "Std Output :".yellow(),
            self.std_output,
            sep = seperator.yellow(),
        )
    }
}

impl fmt::Display for Success {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seperator = "-------------------------------";
        let part1 = format!(
            "{}\n\n",
            if self.correct_answer {
                "Testcase execution success".green().bold().to_string()
            } else {
                format!(
                    "Testcase {}/{} testcase passed",
                    self.total_correct, self.total_testcases
                )
                .red()
                .bold()
                .to_string()
            }
        );
        let testcase_count = self
            .code_answer
            .len()
            .min(usize::from(self.total_testcases));
        let error = self
            .runtime_error
            .as_deref()
            .filter(|error| !error.is_empty());
        let full_error = self
            .full_runtime_error
            .as_deref()
            .filter(|error| !error.is_empty());
        let runtime_error = match (error, full_error) {
            (Some(error), Some(full_error)) => Some(format!(
                "Runtime Error:\nError Message:\n{error}\n\nFull error message:\n{full_error}"
            )),
            (Some(error), None) => Some(format!("Runtime Error:\n{error}")),
            (None, Some(full_error)) => Some(format!("Runtime Error:\n{full_error}")),
            (None, None) => None,
        };
        let mut part2 = Vec::with_capacity(testcase_count);
        for i in 0..testcase_count {
            let is_correct = self.compare_result.chars().nth(i).unwrap_or('0') == '1';
            let testcase_error = if !is_correct && i + 1 == testcase_count {
                runtime_error
                    .as_deref()
                    .map(|error| format!("\n{error}\n"))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            part2.push(format!(
                "{sep}\n{1}\n{sep}\n{0:10}: {2:?}\n{5:10}: {3:?}\n\n{4}{6}",
                "Output",
                if is_correct {
                    format!("Testcase {} execution success", i + 1)
                        .green()
                        .to_string()
                } else {
                    format!("Testcase {} execution failed", i + 1)
                        .red()
                        .to_string()
                },
                self.code_answer[i],
                self.expected_code_answer[i],
                if !self.std_output[i].is_empty() {
                    format!("Std Output :\n{}\n", self.std_output[i])
                } else {
                    String::new()
                },
                "Expected",
                testcase_error,
                sep = seperator.yellow()
            ));
        }
        if testcase_count == 0 {
            if let Some(runtime_error) = &runtime_error {
                part2.push(format!(
                    "{sep}\nTestcase {} failed during execution!\n{sep}\n{runtime_error}\n",
                    usize::from(self.total_correct) + 1,
                    sep = seperator.yellow()
                ));
            }
        }

        let may_tle = {
            // added 200 because leetcode data is not very reliabale
            self.expected_elapsed_time + 200 < self.elapsed_time
        };

        let part3 = format!(
            "{}\n{:10}: {:6} ({}%)\n{}",
            seperator.yellow(),
            "Runtime",
            self.status_runtime.cyan(),
            100 - (self.elapsed_time as u128 * 100)
                .checked_div(self.expected_elapsed_time as u128 + 100)
                .unwrap_or(100)
                .min(100),
            if may_tle {
                "High runtime detected! May lead to TLE\n"
                    .red()
                    .italic()
                    .to_string()
            } else {
                String::new()
            },
        );

        let part4 = format!(
            "{2:10}: {:6} ({}%)\n",
            self.status_memory.cyan(),
            100 - (self.memory as u128 * 100)
                .checked_div(self.expected_memory as u128)
                .unwrap_or(100)
                .min(100),
            "Memory",
        );

        let part5 = format!(
            "{seperator}\n{:10}: {}",
            "Status",
            if self.is_correct() {
                "Testcase execution success".style(Style::new().green().italic())
            } else {
                "Testcase execution failed".style(Style::new().yellow().italic())
            },
            seperator = seperator.yellow()
        );
        write!(f, "{}{}{}{}{}", part1, part2.join(""), part3, part4, part5)
    }
}

impl Success {
    pub fn is_correct(&self) -> bool {
        self.correct_answer
    }
}

#[cfg(test)]
mod tests {
    use super::Success;

    #[test]
    fn display_ignores_trailing_empty_response_entries() {
        let result = Success {
            status_code: 10,
            lang: "rust".to_string(),
            run_success: true,
            status_runtime: "1 ms".to_string(),
            memory: 0,
            code_answer: vec!["1".to_string(), String::new()],
            code_output: vec![],
            std_output: vec![String::new(), String::new()],
            elapsed_time: 1,
            task_finish_time: 1,
            expected_status_code: 10,
            expected_lang: "rust".to_string(),
            expected_run_success: true,
            expected_status_runtime: "1 ms".to_string(),
            expected_memory: 0,
            expected_code_answer: vec!["1".to_string(), String::new()],
            expected_code_output: vec![],
            expected_std_output: vec![String::new(), String::new()],
            expected_elapsed_time: 1,
            expected_task_finish_time: 1,
            correct_answer: true,
            compare_result: "1".to_string(),
            total_correct: 1,
            total_testcases: 1,
            status_memory: "1 MB".to_string(),
            submission_id: String::new(),
            status_msg: "Accepted".to_string(),
            state: "SUCCESS".to_string(),
            runtime_error: None,
            full_runtime_error: None,
        };

        let output = result.to_string();

        assert!(output.contains("Testcase 1 execution success"));
        assert!(!output.contains("Testcase 2 execution failed"));
    }

    #[test]
    fn display_shows_runtime_error_below_failed_testcase_details() {
        let result = Success {
            status_code: 15,
            lang: "cpp".to_string(),
            run_success: false,
            status_runtime: "N/A".to_string(),
            memory: 8_844_000,
            code_answer: vec!["[7,0,8]".to_string(), "[0]".to_string(), String::new()],
            code_output: vec![],
            std_output: vec![String::new(), String::new(), String::new()],
            elapsed_time: 18,
            task_finish_time: 1,
            expected_status_code: 10,
            expected_lang: "cpp".to_string(),
            expected_run_success: true,
            expected_status_runtime: "0".to_string(),
            expected_memory: 8_264_000,
            expected_code_answer: vec![
                "[7,0,8]".to_string(),
                "[0]".to_string(),
                "[8,9,9,9,0,0,0,1]".to_string(),
                String::new(),
            ],
            expected_code_output: vec![],
            expected_std_output: vec![String::new(), String::new(), String::new(), String::new()],
            expected_elapsed_time: 19,
            expected_task_finish_time: 1,
            correct_answer: false,
            compare_result: "110".to_string(),
            total_correct: 2,
            total_testcases: 3,
            status_memory: "N/A".to_string(),
            submission_id: String::new(),
            status_msg: "Runtime Error".to_string(),
            state: "SUCCESS".to_string(),
            runtime_error: Some(
                "Line 8: Char 58: runtime error: member access within null pointer of type 'ListNode' (solution.cpp)"
                    .to_string(),
            ),
            full_runtime_error: Some(
                "Line 8: Char 58: runtime error: member access within null pointer of type 'ListNode' (solution.cpp)\nSUMMARY: UndefinedBehaviorSanitizer: undefined-behavior prog_joined.cpp:17:58"
                    .to_string(),
            ),
        };

        let output = result.to_string();
        let testcase_details = output.find("[8,9,9,9,0,0,0,1]").unwrap();
        let runtime_error = output.find("Runtime Error:\n").unwrap();

        assert!(runtime_error > testcase_details);
        assert!(output.contains(
            "Line 8: Char 58: runtime error: member access within null pointer of type 'ListNode' (solution.cpp)"
        ));
        assert!(output.contains("SUMMARY: UndefinedBehaviorSanitizer"));

        let mut result = result;
        result.code_answer.clear();
        result.total_correct = 0;
        result.compare_result.clear();
        result.runtime_error = Some(
            "Line 5: Char 29: runtime error: constructor call on address 0x502000000150 with insufficient space for an object of type 'ListNode' (solution.cpp)"
                .to_string(),
        );
        result.full_runtime_error = Some(
            "Line 5: Char 29: runtime error: constructor call on address 0x502000000150 with insufficient space for an object of type 'ListNode' (solution.cpp)\n0x502000000150: note: pointer points here\n 00 00 00 00  be be be be be be be be  be be be be be be be be  00 00 00 00 00 00 00 00  00 00 00 00\n              ^\nSUMMARY: UndefinedBehaviorSanitizer: undefined-behavior prog_joined.cpp:14:29"
                .to_string(),
        );

        let output = result.to_string();
        assert!(output.contains("Testcase 1 failed during execution!"));
        assert!(output.contains("note: pointer points here"));
        assert!(output.contains("SUMMARY: UndefinedBehaviorSanitizer"));
    }
}
