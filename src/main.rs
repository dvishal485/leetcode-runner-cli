use crate::args::{AuthArgs, Cli, Commands};
use crate::auth::cdp::{find_chromium_binary, interactive_login_and_save};
use crate::auth::refresh::{
    RefreshOutcome, maybe_spawn_background_refresh, refresh_session_silent,
};
use crate::auth::scheduler::{disable_auto_refresh, enable_auto_refresh, scheduler_status_summary};
use crate::auth::storage::{CredentialStore, format_unix_utc};
use crate::auth::verify_or_login;
use crate::file_parser::codefile::CodeFile;
use crate::question_resolver::resolve_question_to_slug;
use crate::utils::{execute_testcases, pack, submit};

use clap::{CommandFactory, Parser};
use clap_complete::aot::{Shell, generate};
use color_eyre::eyre::{self, Result, bail};
use color_eyre::owo_colors::OwoColorize;
use handlers::leetcode::LeetCode;

mod args;
mod auth;
mod file_parser;
mod handlers;
mod question_resolver;
mod utils;

const GIT_README: &str = "README.md";
const DAILY_CHALLENGE: &str = "daily_challenge.html";

fn main() -> Result<()> {
    color_eyre::install()?;

    let cli = Cli::parse();
    let Some(command) = cli.command else {
        return Ok(());
    };

    if let Commands::Completions { shell } = command {
        let shell = shell.or_else(Shell::from_env).ok_or_else(|| {
            eyre::eyre!(
                "Could not detect shell from environment. Specify one explicitly: bash, elvish, fish, powershell, or zsh"
            )
        })?;
        let mut cmd = Cli::command();
        let bin_name = cmd.get_name().to_string();
        generate(shell, &mut cmd, bin_name, &mut std::io::stdout());
        return Ok(());
    }

    let store = CredentialStore::new()?;

    if let Commands::Auth(auth_args) = command {
        return handle_auth(store, auth_args);
    }

    let lc = LeetCode::new().authenticate_from_store(store)?;
    maybe_spawn_background_refresh(&lc.auth_config());

    match command {
        Commands::Auth(_) | Commands::Completions { .. } => unreachable!(),
        Commands::DailyChallenge { no_code_save } => {
            let daily_challenge = lc.get_daily_challenge()?;
            println!("Today's Daily Challenge:\n{}", daily_challenge);
            let title = daily_challenge.question.titleSlug;
            if !no_code_save {
                lc.save_boiler_code(&title)?;
            }

            let question = lc.question_content(&title)?;
            std::fs::write(DAILY_CHALLENGE, question.content)?;
            println!("Saved question as HTML to {}", DAILY_CHALLENGE.cyan());
            open::that(DAILY_CHALLENGE)?;
        }
        Commands::Question {
            question_name,
            no_code_save,
        } => {
            let slug = resolve_question_to_slug(lc.http_client(), &question_name)?;
            if !no_code_save {
                lc.save_boiler_code(&slug)?;
            }

            let question_id = lc.question_metadata(&slug)?.questionId;
            let question = lc.question_content(&slug)?;
            let filename = format!("{question_id}-{slug}.html");
            // save to filename
            std::fs::write(&filename, question.content)?;
            println!("Saved question as HTML to {}", filename.cyan());
            open::that(filename)?;
        }
        Commands::Run {
            file,
            testcase_file: testcases,
            download_testcases,
        } => {
            execute_testcases(file, testcases, download_testcases, &lc)?;
        }
        Commands::FastSubmit { file } => {
            let code_file = if let Some(path) = file {
                CodeFile::from_file(&path)?
            } else {
                CodeFile::from_dir(".")?
            };

            submit(&lc, code_file)?;
        }
        Commands::Submit {
            file,
            testcase_file: testcases,
            download_testcases,
        } => {
            let (is_correct, code_file) =
                execute_testcases(file, testcases, download_testcases, &lc)?;
            if is_correct {
                submit(&lc, code_file)?;
            } else {
                println!(
                    "{}",
                    "Submission skipped because one or more testcases failed."
                        .red()
                        .bold()
                );
            }
        }
        Commands::Pack {
            file,
            testcase_file,
            strip_code,
            code_only,
        } => pack(&lc, file, testcase_file, strip_code, code_only)?,
    };

    Ok(())
}

fn handle_auth(store: CredentialStore, args: AuthArgs) -> Result<()> {
    if let Some(browser_path) = args.browser {
        let resolved = find_chromium_binary(Some(&browser_path))?;
        let mut config = store.load_config()?;
        config.browser_path = Some(resolved.clone());
        store.save_config(&config)?;
        println!("Saved Chromium browser path: {}", resolved.display());

        let has_other_action = args.login
            || args.refresh
            || args.status
            || args.logout
            || args.enable_auto_refresh
            || args.disable_auto_refresh;
        if !has_other_action {
            return Ok(());
        }
    }

    if args.logout {
        store.clear_secrets()?;
        disable_auto_refresh(&store)?;

        let mut config = store.load_config()?;
        config.username = None;
        config.expires_at = None;
        config.last_verified_at = None;
        config.user_agent = None;
        config.auto_refresh_enabled = false;
        store.save_config(&config)?;

        let profile_dir = store.browser_profile_dir();
        if profile_dir.exists() {
            std::fs::remove_dir_all(&profile_dir)?;
        }
        println!("Logged out and cleared stored credentials.");
        return Ok(());
    }

    if args.enable_auto_refresh {
        enable_auto_refresh(&store)?;
        println!("Enabled periodic background session refresh.");
        return Ok(());
    }

    if args.disable_auto_refresh {
        disable_auto_refresh(&store)?;
        println!("Disabled periodic background session refresh.");
        return Ok(());
    }

    if args.refresh {
        match refresh_session_silent(&store)? {
            RefreshOutcome::RefreshedViaHttp => {
                println!("Session verified via HTTP.");
                return Ok(());
            }
            RefreshOutcome::RefreshedViaHeadlessCdp => {
                println!("Session refreshed via headless browser.");
                return Ok(());
            }
            RefreshOutcome::SkippedLockHeld => {
                return Ok(());
            }
            RefreshOutcome::NoSession | RefreshOutcome::SessionExpired => {
                bail!(
                    "Session missing or expired. Run `leetcode-runner-cli auth --login` in an interactive terminal."
                );
            }
        }
    }

    if args.status {
        let config = store.load_config()?;
        let keyring_state = match store.load_secrets() {
            Ok(Some(_)) => "present".green().to_string(),
            Ok(None) => "empty (signed out)".yellow().to_string(),
            Err(err) => format!("error ({})", err).red().to_string(),
        };
        let username = config.username.as_deref().unwrap_or("<not signed in>");
        let expires = config
            .expires_at
            .map(format_unix_utc)
            .unwrap_or_else(|| "unknown".to_string());
        let verified = config
            .last_verified_at
            .map(format_unix_utc)
            .unwrap_or_else(|| "never".to_string());
        let browser = config
            .browser_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "auto-detect".to_string());

        println!("{:18}: {}", "Username", username);
        println!("{:18}: {}", "Keyring", keyring_state);
        println!("{:18}: {}", "Cookie Expires", expires);
        println!("{:18}: {}", "Last Verified", verified);
        println!("{:18}: {}", "Browser", browser);
        println!(
            "{:18}: {}",
            "Auto-Refresh",
            scheduler_status_summary(&config)
        );
        println!("{:18}: {}", "Config File", store.config_path().display());
        return Ok(());
    }

    if args.login {
        let (secrets, config) = interactive_login_and_save(&store, true)?;
        let uname = config.username.as_deref().unwrap_or("LeetCode user");
        println!("{} {}", "Authenticated as".green().bold(), uname.cyan());
        let lc = LeetCode::new().authenticate_with_session(store, secrets, config)?;
        if let Ok(metadata) = lc.get_metadata() {
            println!("{}", metadata);
        }
        return Ok(());
    }

    // Default `auth` / `a`: verify current session or open interactive popup login
    let (secrets, config) = verify_or_login(&store)?;
    let lc = LeetCode::new().authenticate_with_session(store, secrets, config)?;
    let metadata = lc.get_metadata()?;
    println!("{}", metadata);
    Ok(())
}
