use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(clap::Args, Debug, Default)]
pub struct AuthArgs {
    /// Force a fresh interactive browser login (clears existing CLI cookies)
    #[arg(long)]
    pub login: bool,
    /// Silently refresh the stored session
    #[arg(long)]
    pub refresh: bool,
    /// Print authentication, keyring, expiry, and scheduler status
    #[arg(long)]
    pub status: bool,
    /// Clear stored credentials, browser profile, and auto-refresh job
    #[arg(long)]
    pub logout: bool,
    /// Save a custom Chromium-based browser binary path
    #[arg(long, value_name = "PATH")]
    pub browser: Option<PathBuf>,
    /// Enable OS-native periodic background session refresh
    #[arg(long, conflicts_with = "disable_auto_refresh")]
    pub enable_auto_refresh: bool,
    /// Disable OS-native periodic background session refresh
    #[arg(long, conflicts_with = "enable_auto_refresh")]
    pub disable_auto_refresh: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Authenticate with LeetCode
    #[command(visible_alias = "-a")]
    Auth(AuthArgs),
    /// Executes code with testcases
    #[command(visible_alias = "-r")]
    Run {
        #[arg(short, long)]
        /// File to execute
        file: Option<PathBuf>,
        #[arg(short, long)]
        /// Testcases to run
        testcase_file: Option<String>,
    },
    /// Submits code to LeetCode
    #[command(visible_alias = "-fs")]
    FastSubmit {
        #[arg(short, long)]
        /// File to submit
        file: Option<PathBuf>,
    },
    #[command(visible_alias = "-s")]
    Submit {
        #[arg(short, long)]
        /// File to submit
        file: Option<PathBuf>,
        #[arg(short, long)]
        /// Testcases to run
        testcase_file: Option<String>,
    },
    /// Save a question as HTML
    #[command(visible_alias = "-q")]
    Question {
        /// Question number, title slug, or URL (e.g., 875, #875, koko-eating-bananas, or https://leetcode.com/problems/koko-eating-bananas/)
        #[arg(value_name = "QUESTION")]
        question_name: String,
        /// Flag to not save the boilerplate code
        #[arg(short, long)]
        no_code_save: bool,
    },
    /// Save today's daily challenge as HTML
    #[command(visible_alias = "-d")]
    DailyChallenge {
        /// Flag to not save the boilerplate code
        #[arg(short, long)]
        no_code_save: bool,
    },
    /// Packs the solution with the question into a directory
    #[command(visible_alias = "-p")]
    Pack {
        #[arg(short, long)]
        /// File to pack
        file: Option<PathBuf>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_cli_flags_and_alias_parse() {
        let cli = Cli::try_parse_from(["leetcode-runner-cli", "-a"]).unwrap();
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

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "auth", "--disable-auto-refresh"])
            .unwrap();
        match cli.command {
            Some(Commands::Auth(a)) => assert!(a.disable_auto_refresh),
            _ => panic!("expected Auth"),
        }

        // Conflicting flags rejected
        assert!(Cli::try_parse_from([
            "leetcode-runner-cli",
            "auth",
            "--enable-auto-refresh",
            "--disable-auto-refresh",
        ])
        .is_err());
    }

    #[test]
    fn question_cli_flags_and_alias_parse() {
        let cli = Cli::try_parse_from(["leetcode-runner-cli", "-q", "875"]).unwrap();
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

        let cli = Cli::try_parse_from(["leetcode-runner-cli", "-q", "#875", "--no-code-save"])
            .unwrap();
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
}
