use std::path::PathBuf;

use clap::builder::styling::{AnsiColor, Effects, Styles};
use clap::{Parser, Subcommand, ValueHint};
use clap_complete::aot::Shell;

const fn clap_styles() -> Styles {
    Styles::styled()
        .header(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
        .usage(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
        .literal(AnsiColor::Cyan.on_default().effects(Effects::BOLD))
        .placeholder(AnsiColor::Cyan.on_default())
        .valid(AnsiColor::Green.on_default().effects(Effects::BOLD))
        .invalid(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
        .error(AnsiColor::Red.on_default().effects(Effects::BOLD))
}

#[derive(Parser)]
#[command(
    version,
    arg_required_else_help = true,
    propagate_version = true,
    styles = clap_styles()
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(clap::Args, Debug, Default)]
pub struct AuthArgs {
    /// Force a fresh interactive browser login (clears existing CLI cookies)
    #[arg(short = 'l', long)]
    pub login: bool,
    /// Silently refresh the stored session
    #[arg(short = 'r', long)]
    pub refresh: bool,
    /// Print authentication, keyring, expiry, and scheduler status
    #[arg(short = 's', long)]
    pub status: bool,
    /// Clear stored credentials, browser profile, and auto-refresh job
    #[arg(short = 'o', long)]
    pub logout: bool,
    /// Save a custom Chromium-based browser binary path
    #[arg(short = 'b', long, value_name = "PATH", value_hint = ValueHint::FilePath)]
    pub browser: Option<PathBuf>,
    /// Enable OS-native periodic background session refresh
    #[arg(short = 'e', long, conflicts_with = "disable_auto_refresh")]
    pub enable_auto_refresh: bool,
    /// Disable OS-native periodic background session refresh
    #[arg(short = 'd', long, conflicts_with = "enable_auto_refresh")]
    pub disable_auto_refresh: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Authenticate with LeetCode
    #[command(visible_alias = "a")]
    Auth(AuthArgs),
    /// Executes code with testcases
    #[command(visible_alias = "r")]
    Run {
        #[arg(short = 'f', long, value_hint = ValueHint::FilePath)]
        /// File to execute
        file: Option<PathBuf>,
        #[arg(short = 't', long, value_hint = ValueHint::FilePath)]
        /// Testcases to run
        testcase_file: Option<PathBuf>,
        /// Fetch and replace the default testcase file
        #[arg(short = 'd', long)]
        download_testcases: bool,
    },
    /// Submits code to LeetCode
    #[command(visible_alias = "fs")]
    FastSubmit {
        #[arg(short = 'f', long, value_hint = ValueHint::FilePath)]
        /// File to submit
        file: Option<PathBuf>,
    },
    /// Runs testcases and submits code to LeetCode
    #[command(visible_alias = "s")]
    Submit {
        #[arg(short = 'f', long, value_hint = ValueHint::FilePath)]
        /// File to submit
        file: Option<PathBuf>,
        #[arg(short = 't', long, value_hint = ValueHint::FilePath)]
        /// Testcases to run
        testcase_file: Option<PathBuf>,
        /// Fetch and replace the default testcase file
        #[arg(short = 'd', long)]
        download_testcases: bool,
    },
    /// Save a question as HTML
    #[command(visible_alias = "q")]
    Question {
        /// Question number, title slug, or URL (e.g., 875, #875, koko-eating-bananas, or https://leetcode.com/problems/koko-eating-bananas/)
        #[arg(value_name = "QUESTION", value_hint = ValueHint::Other)]
        question_name: String,
        /// Flag to not save the boilerplate code
        #[arg(short = 'n', long)]
        no_code_save: bool,
    },
    /// Save today's daily challenge as HTML
    #[command(visible_alias = "d")]
    DailyChallenge {
        /// Flag to not save the boilerplate code
        #[arg(short = 'n', long)]
        no_code_save: bool,
    },
    /// Packs the solution with the question into a directory
    #[command(visible_alias = "p")]
    Pack {
        #[arg(short = 'f', long, value_hint = ValueHint::FilePath)]
        /// File to pack
        file: Option<PathBuf>,
        #[arg(short = 't', long, value_hint = ValueHint::FilePath)]
        /// Testcases to include in the packed directory
        testcase_file: Option<PathBuf>,
        /// Exclude code outside the LeetCode solution delimiters
        #[arg(short = 's', long)]
        strip_code: bool,
        /// Pack only the solution file, without a README or testcase file
        #[arg(short = 'c', long)]
        code_only: bool,
    },
    /// Generate shell completions
    #[command(visible_alias = "comp")]
    Completions {
        /// Target shell (auto-detected from $SHELL if omitted)
        #[arg(value_enum)]
        shell: Option<Shell>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_cli_flags_and_alias_parse() {
        let cli = Cli::try_parse_from(["leetcode-runner-cli", "a"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::Auth(_))));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "auth", "--login"]).unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.login),
            _ => panic!("expected Auth"),
        }

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "auth", "--status"]).unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.status),
            _ => panic!("expected Auth"),
        }

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "auth", "--refresh"]).unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.refresh),
            _ => panic!("expected Auth"),
        }

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "auth", "--logout"]).unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.logout),
            _ => panic!("expected Auth"),
        }

        let cli = Cli::try_parse_from([
            "leetcode-runner-cli",
            "auth",
            "--browser",
            "/usr/bin/chromium",
        ])
        .unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => {
                assert_eq!(a.browser, Some(PathBuf::from("/usr/bin/chromium")))
            }
            _ => panic!("expected Auth"),
        }

        let cli =
            Cli::try_parse_from(["leetcode-runner-cli", "auth", "--enable-auto-refresh"]).unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.enable_auto_refresh),
            _ => panic!("expected Auth"),
        }

        let cli =
            Cli::try_parse_from(["leetcode-runner-cli", "auth", "--disable-auto-refresh"]).unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.disable_auto_refresh),
            _ => panic!("expected Auth"),
        }

        let cli = Cli::try_parse_from([
            "leetcode-runner-cli",
            "auth",
            "-l",
            "-r",
            "-s",
            "-o",
            "-b",
            "/usr/bin/chromium",
            "-e",
        ])
        .unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => {
                assert!(a.login);
                assert!(a.refresh);
                assert!(a.status);
                assert!(a.logout);
                assert_eq!(a.browser, Some(PathBuf::from("/usr/bin/chromium")));
                assert!(a.enable_auto_refresh);
            }
            _ => panic!("expected Auth"),
        }

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "auth", "-d"]).unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.disable_auto_refresh),
            _ => panic!("expected Auth"),
        }

        // Conflicting flags rejected
        assert!(
            Cli::try_parse_from([
                "leetcode-runner-cli",
                "auth",
                "--enable-auto-refresh",
                "--disable-auto-refresh",
            ])
            .is_err()
        );
    }

    #[test]
    fn question_cli_flags_and_alias_parse() {
        let cli = Cli::try_parse_from(["leetcode-runner-cli", "q", "875"]).unwrap();
        match cli.command {
            Some(Commands::Question {
                question_name,
                no_code_save,
            }) => {
                assert_eq!(question_name, "875");
                assert!(!no_code_save);
            }
            _ => panic!("expected Question"),
        }

        let cli =
            Cli::try_parse_from(["leetcode-runner-cli", "q", "#875", "--no-code-save"]).unwrap();
        match cli.command {
            Some(Commands::Question {
                question_name,
                no_code_save,
            }) => {
                assert_eq!(question_name, "#875");
                assert!(no_code_save);
            }
            _ => panic!("expected Question"),
        }

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "question", "Two Sum"]).unwrap();
        match cli.command {
            Some(Commands::Question {
                question_name,
                no_code_save,
            }) => {
                assert_eq!(question_name, "Two Sum");
                assert!(!no_code_save);
            }
            _ => panic!("expected Question"),
        }
    }

    #[test]
    fn remaining_subcommand_aliases_parse() {
        let cli = Cli::try_parse_from(["leetcode-runner-cli", "r"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::Run { .. })));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "fs"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::FastSubmit { .. })));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "s"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::Submit { .. })));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "d"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::DailyChallenge { .. })));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "p"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Pack {
                file: None,
                testcase_file: None,
                strip_code: false,
                code_only: false,
            })
        ));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "pack", "--code-only"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Pack {
                file: None,
                code_only: true,
                ..
            })
        ));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "comp"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Completions { shell: None })
        ));
    }

    #[test]
    fn short_option_aliases_parse() {
        let cli = Cli::try_parse_from([
            "leetcode-runner-cli",
            "r",
            "-f",
            "main.rs",
            "-t",
            "testcase.txt",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Run {
                file: Some(file),
                testcase_file: Some(testcase_file),
                download_testcases: false
            }) if file == *"main.rs" && testcase_file == *"testcase.txt"
        ));

        let cli =
            Cli::try_parse_from(["leetcode-runner-cli", "r", "-d", "-t", "custom.txt"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Run {
                testcase_file: Some(testcase_file),
                download_testcases: true,
                ..
            }) if testcase_file == *"custom.txt"
        ));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "q", "two-sum", "-n"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Question {
                question_name,
                no_code_save: true
            }) if question_name == "two-sum"
        ));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "d", "-n"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::DailyChallenge { no_code_save: true })
        ));

        let cli = Cli::try_parse_from([
            "leetcode-runner-cli",
            "p",
            "-f",
            "main.rs",
            "-t",
            "cases.txt",
            "-s",
            "-c",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Pack {
                file: Some(file),
                testcase_file: Some(testcase_file),
                strip_code: true,
                code_only: true
            }) if file == *"main.rs" && testcase_file == *"cases.txt"
        ));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "fs", "-f", "main.rs"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::FastSubmit {
                file: Some(file)
            }) if file == *"main.rs"
        ));

        let cli = Cli::try_parse_from([
            "leetcode-runner-cli",
            "s",
            "-f",
            "main.rs",
            "-t",
            "testcase.txt",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Submit {
                file: Some(file),
                testcase_file: Some(testcase_file),
                download_testcases: false
            }) if file == *"main.rs" && testcase_file == *"testcase.txt"
        ));

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "s", "-d"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Submit {
                download_testcases: true,
                ..
            })
        ));
    }

    #[test]
    fn cli_debug_assert() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn completions_subcommand_parses_and_generates() {
        use clap::{CommandFactory, ValueEnum};
        use clap_complete::aot::generate;

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "completions"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Completions { shell: None })
        ));

        for &shell in Shell::value_variants() {
            let cli =
                Cli::try_parse_from(["leetcode-runner-cli", "completions", &shell.to_string()])
                    .unwrap();
            match cli.command {
                Some(Commands::Completions {
                    shell: Some(parsed),
                }) => assert_eq!(parsed, shell),
                _ => panic!("expected Completions for {shell}"),
            }

            let mut cmd = Cli::command();
            let bin_name = cmd.get_name().to_string();
            let mut buf = Vec::new();
            generate(shell, &mut cmd, bin_name, &mut buf);
            let script = String::from_utf8(buf).expect("valid UTF-8 completion script");
            assert!(!script.is_empty(), "empty completion script for {shell}");
            assert!(
                script.contains("leetcode-runner-cli"),
                "completion script for {shell} missing binary name"
            );
            assert!(
                script.contains("completions"),
                "completion script for {shell} missing completions subcommand"
            );
            assert!(
                script.contains("code-only"),
                "completion script for {shell} missing code-only option"
            );
            if shell.to_string() == "fish" {
                assert!(
                    script.contains("-s c -l code-only"),
                    "Fish completion script missing the -c alias"
                );
            }
        }
    }
}
