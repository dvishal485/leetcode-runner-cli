use std::path::{Path, PathBuf};

use crate::GIT_README;
use crate::file_parser::codefile::CodeFile;
use crate::handlers::leetcode::{Authorized, LeetCode};
use crate::handlers::utils::{ExecutionResult, SubmissionResult};

use color_eyre::eyre::{Result, bail};

/// The first element of the return tuple indicates whether the answer is correct.
pub(crate) fn execute_testcases<P: AsRef<Path>, Q: AsRef<Path>>(
    file_path: Option<P>,
    testcases: Option<Q>,
    download_testcases: bool,
    lc: &LeetCode<Authorized>,
) -> Result<(bool, CodeFile)> {
    let code_file = if let Some(path) = file_path {
        CodeFile::from_file(path)?
    } else {
        CodeFile::from_dir(".")?
    };

    let is_default_testcase_file = testcases.is_none();
    let testcase_file = testcases
        .map(|path| path.as_ref().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("testcase.txt"));
    let eval_res = lc.execute_with_testcase_file(
        &code_file,
        &testcase_file,
        download_testcases,
        is_default_testcase_file,
    )?;
    match eval_res {
        ExecutionResult::Success(result) => {
            println!("{}", result);
            Ok((result.is_correct(), code_file))
        }
        ExecutionResult::LimitExceeded(limit_exceeded) => {
            println!("{limit_exceeded}");
            Ok((false, code_file))
        }
        ExecutionResult::CompileError(compile_error) => {
            println!("{compile_error}");
            Ok((false, code_file))
        }
        ExecutionResult::RuntimeError(runtime_error) => {
            println!("{runtime_error}");
            Ok((false, code_file))
        }
        ExecutionResult::PendingResult(pending) => {
            println!("{pending}");
            Ok((false, code_file))
        }
        ExecutionResult::WrongTestcase(wrong_testcase) => {
            println!("{wrong_testcase}");
            Ok((false, code_file))
        }
        ExecutionResult::Unknown(_) => bail!("Unknown error occured"),
    }
}

pub(crate) fn submit(lc: &LeetCode<Authorized>, code_file: CodeFile) -> Result<()> {
    match lc.submit(&code_file)? {
        SubmissionResult::Success(success) => println!("{}", success),
        SubmissionResult::LimitExceeded(wrong) => println!("{wrong}"),
        SubmissionResult::PendingResult(state) => println!("{state}"),
        SubmissionResult::CompileError(compile_err) => println!("{compile_err}"),
        SubmissionResult::RuntimeError(runtime_error) => println!("{runtime_error}"),
        SubmissionResult::Wrong(wrong) => println!("{wrong}"),
        SubmissionResult::Unknown(_) => bail!("Unknown error occured"),
    };

    Ok(())
}

fn packed_code_path(pack_dir: &Path, source_path: &Path, extension: &str) -> PathBuf {
    let default_path = pack_dir.join(format!("main.{extension}"));
    if !default_path.exists() {
        default_path
    } else {
        match source_path.file_name() {
            Some(filename) => pack_dir.join(filename),
            None => default_path,
        }
    }
}

pub(crate) fn pack(
    lc: &LeetCode<Authorized>,
    file: Option<std::path::PathBuf>,
    testcase_file: Option<PathBuf>,
    strip_code: bool,
    code_only: bool,
) -> Result<()> {
    let code_file = if let Some(path) = file {
        CodeFile::from_file(&path)?
    } else {
        CodeFile::from_dir(".")?
    };
    let question_metadata = lc.question_metadata(&code_file.question_title)?;
    let pack_dir = format!(
        "{}-{}",
        question_metadata.questionId, code_file.question_title
    );
    let question = if code_only {
        None
    } else {
        Some(lc.question_content(&code_file.question_title)?)
    };
    let testcase_source = if code_only {
        None
    } else {
        match testcase_file {
            Some(path) => Some(path),
            None => {
                let path = PathBuf::from("testcase.txt");
                if lc.testcase_file_belongs_to_question(
                    &path,
                    &question_metadata.questionId,
                    &code_file.question_title,
                )? {
                    Some(path)
                } else {
                    None
                }
            }
        }
    };

    // create a directory if it doesn't exists with the question id and slug
    // create a README.md file with the question description
    // create a file with the code
    std::fs::create_dir_all(&pack_dir)?;

    let output_path = packed_code_path(
        Path::new(&pack_dir),
        &code_file.path,
        code_file.language.extension(),
    );
    if strip_code {
        std::fs::write(&output_path, code_file.code)?;
    } else {
        let source_path = code_file.path.canonicalize()?;
        let output_is_source = output_path.exists() && output_path.canonicalize()? == source_path;
        if !output_is_source {
            std::fs::copy(source_path, &output_path)?;
        }
    }
    if let Some(question) = question {
        if let Some(testcase_source) = testcase_source {
            let filename = testcase_source
                .file_name()
                .ok_or_else(|| color_eyre::eyre::eyre!("Testcase path must include a filename"))?;
            let testcase_output = Path::new(&pack_dir).join(filename);
            let readme_path = Path::new(&pack_dir).join(GIT_README);
            if testcase_output == output_path || testcase_output == readme_path {
                bail!(
                    "Testcase filename {} conflicts with a packed output file",
                    filename.to_string_lossy()
                );
            }
            let testcase_source = testcase_source.canonicalize()?;
            let output_is_source =
                testcase_output.exists() && testcase_output.canonicalize()? == testcase_source;
            if !output_is_source {
                std::fs::copy(testcase_source, testcase_output)?;
            }
        }

        // dont create readme if it exists
        let question_readme_path = Path::new(&pack_dir).join(GIT_README);
        match std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&question_readme_path)
        {
            Ok(mut readme_file) => {
                println!(
                    "You can write your notes about question in {}",
                    question_readme_path.display()
                );
                std::io::Write::write_all(
                    &mut readme_file,
                    format!(
                        "# {title}\n[Link to Problem](https://leetcode.com/problems/{title}/description)\n\n",
                        title = code_file.question_title
                    )
                    .as_bytes(),
                )?;
                std::io::Write::write_all(&mut readme_file, question.content.as_bytes())?;
            }
            _ => {
                println!("{} already exists, skipping creation.", GIT_README);
            }
        };

        let mut root_readme_file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(GIT_README)?;
        let mut write_to_root = true;
        let root_readme_entry = format!(
            "- [{title}]({pack_dir}/)\n",
            title = code_file.question_title
        );
        if root_readme_file.metadata()?.len() == 0 {
            std::io::Write::write_all(
                &mut root_readme_file,
                "# LeetCode Solutions\n\n".as_bytes(),
            )?;
        } else {
            let mut contents = String::new();
            std::io::Read::read_to_string(&mut root_readme_file, &mut contents)?;
            if contents.contains(&root_readme_entry) {
                write_to_root = false
            }
        }
        if write_to_root {
            std::io::Write::write_all(&mut root_readme_file, root_readme_entry.as_bytes())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "{}-pack-output-{}-{}",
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
    fn pack_uses_default_name_until_it_exists_then_preserves_source_name() {
        let temp_dir = TempDir::new();
        let source_path = Path::new("src/solution.rs");
        let default_path = temp_dir.0.join("main.rs");

        assert_eq!(
            packed_code_path(&temp_dir.0, source_path, "rs"),
            default_path
        );
        std::fs::write(&default_path, "first packed source").unwrap();

        assert_eq!(
            packed_code_path(&temp_dir.0, source_path, "rs"),
            temp_dir.0.join("solution.rs")
        );
        assert_eq!(
            packed_code_path(&temp_dir.0, Path::new("src/main.rs"), "rs"),
            default_path
        );
    }
}
