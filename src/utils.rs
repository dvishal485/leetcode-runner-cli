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

    let testcase_file = testcases
        .map(|path| path.as_ref().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("testcase.txt"));
    let eval_res = lc.execute_with_testcase_file(&code_file, &testcase_file, download_testcases)?;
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

pub(crate) fn pack(
    lc: &LeetCode<Authorized>,
    file: Option<std::path::PathBuf>,
    code_only: bool,
) -> Result<()> {
    let code_file = if let Some(path) = file {
        CodeFile::from_file(&path)?
    } else {
        CodeFile::from_dir(".")?
    };
    let question = lc.question_content(&code_file.question_title)?;

    // create a directory if it doesn't exists with name of question
    // create a README.md file with the question description
    // create a file with the code
    std::fs::create_dir_all(&code_file.question_title)?;

    let output_path = Path::new(&code_file.question_title)
        .join(format!("main.{}", code_file.language.extension()));
    if code_only {
        std::fs::write(&output_path, code_file.code)?;
    } else {
        let source_path = code_file.path.canonicalize()?;
        let output_is_source = output_path.exists() && output_path.canonicalize()? == source_path;
        if !output_is_source {
            std::fs::copy(source_path, output_path)?;
        }
    }

    // dont create readme if it exists
    match std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(format!("{}/{}", code_file.question_title, GIT_README))
    {
        Ok(mut readme_file) => {
            println!(
                "You can write your notes about question in {}/README.md",
                code_file.question_title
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
    if root_readme_file.metadata()?.len() == 0 {
        std::io::Write::write_all(&mut root_readme_file, "# LeetCode Solutions\n\n".as_bytes())?;
    } else {
        let mut contents = String::new();
        std::io::Read::read_to_string(&mut root_readme_file, &mut contents)?;
        if let Some(i) = contents.find(&code_file.question_title)
            && *contents
                .as_bytes()
                .get(i + code_file.question_title.len())
                .unwrap_or(&b'-')
                == b']'
        {
            // this is important as questions have variation
            // like "frog-jump", "frog-jump-ii"
            write_to_root = false
        }
    }
    if write_to_root {
        std::io::Write::write_all(
            &mut root_readme_file,
            format!("- [{title}]({title}/)\n", title = code_file.question_title,).as_bytes(),
        )?;
    }
    Ok(())
}
