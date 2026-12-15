# LeetCode Runner CLI

Run LeetCode example testcases, execute custom testcases, and submit solutions from
the command line.

[![Crates.io](https://img.shields.io/crates/v/leetcode-runner-cli)](https://crates.io/crates/leetcode-runner-cli)
[![GitHub license](https://img.shields.io/github/license/dvishal485/leetcode-runner-cli)](LICENSE)
[![GitHub issues](https://img.shields.io/github/issues/dvishal485/leetcode-runner-cli)](https://github.com/dvishal485/leetcode-runner-cli/issues)

![LeetCode Runner CLI banner](cli-banner.png)

> **Disclaimer:** This is an independent project and is not affiliated with,
> endorsed by, or officially supported by LeetCode.

## Features

- Interactive browser-based authentication for email/password and OAuth accounts
- Secure session storage in the operating system keyring
- Automatic session verification and optional background refresh
- Fetch a named question or today's daily challenge
- Run default or custom testcases
- Submit solutions after or without a testcase run
- Pack a solution and question description into a directory
- Support for 18 built-in language mappings

## Requirements

- A [Rust toolchain](https://www.rust-lang.org/tools/install) when building from source
- [Nix](https://nixos.org/download/) with flakes enabled for the reproducible Nix build
- A LeetCode account
- A desktop keyring and an installed Chromium-based browser for interactive sign-in

Linux authentication additionally requires a running Secret Service provider, such as
`gnome-keyring` or `kwallet`, and may require `pkg-config` and OpenSSL development packages.

## Installation

### Cargo

```bash
cargo install leetcode-runner-cli
```

### Pre-built binaries

Download the appropriate archive from the
[GitHub Releases](https://github.com/dvishal485/leetcode-runner-cli/releases) page,
extract it, and place the executable on your `PATH`.

### Build from source

```bash
git clone https://github.com/dvishal485/leetcode-runner-cli.git
cd leetcode-runner-cli
cargo install --path .
```

For a Linux source build, install the required native packages first. For example,
on Debian/Ubuntu:

```bash
sudo apt-get install pkg-config libssl-dev
```

### Nix

The repository includes a Nix flake that builds the CLI with its Rust toolchain and
native dependencies. Flakes must be enabled in your Nix configuration.

Run directly from GitHub without cloning:

```bash
nix run github:dvishal485/leetcode-runner-cli -- --help
nix run github:dvishal485/leetcode-runner-cli -- auth
```

Install from the GitHub flake:

```bash
nix profile install github:dvishal485/leetcode-runner-cli
leetcode-runner-cli --help
```

#### Add to your NixOS flake

Add the CLI as an input in your system flake's `flake.nix`:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    leetcode-runner-cli.url = "github:dvishal485/leetcode-runner-cli";
  };

  outputs = { nixpkgs, leetcode-runner-cli, ... }:
    let
      system = "x86_64-linux";
    in {
      nixosConfigurations.my-host = nixpkgs.lib.nixosSystem {
        inherit system;
        modules = [{
          environment.systemPackages = [
            leetcode-runner-cli.packages.${system}.default
          ];
        }];
      };
    };
}
```

Replace `my-host` with your NixOS configuration name and set `system` to your
machine architecture (for example, `aarch64-linux`). Then apply the configuration:

```bash
nix flake lock
sudo nixos-rebuild switch --flake .#my-host
leetcode-runner-cli --help
```

From a cloned checkout, build the default package or enter the development shell:

```bash
git clone https://github.com/dvishal485/leetcode-runner-cli.git
cd leetcode-runner-cli

nix build
./result/bin/leetcode-runner-cli --help

nix develop
cargo test
```

The development shell provides Rust, Clippy, rustfmt, `pkg-config`, OpenSSL, and
AWS-LC. If you use NixOS and have not enabled flakes, add `nix-command flakes` to
the Nix experimental features for the commands above.

The installed Nix package places generated Bash, Fish, PowerShell, and Zsh
completions in their standard completion directories. The Elvish script is available
at `share/leetcode-runner-cli/completions/leetcode-runner-cli.elv` in the package
output.

### Platform notes

- **Linux:** Use an active, unlocked desktop keyring. Supported Chromium-based
  browser executables include Chrome, Chromium, Brave, and Microsoft Edge.
- **macOS:** Session secrets use macOS Keychain.
- **Windows:** Session secrets use Windows Credential Manager.

## Quick start

```bash
# Sign in interactively
leetcode-runner-cli auth

# Fetch a question and generate boilerplate code
leetcode-runner-cli question koko-eating-bananas
leetcode-runner-cli question 987 # https://leetcode.com/problems/vertical-order-traversal-of-a-binary-tree/

# Run the example testcases
leetcode-runner-cli run --file main.rs

# Run custom testcases
leetcode-runner-cli run --file main.rs --testcase-file testcase.txt

# Run testcases and submit only when they pass
leetcode-runner-cli submit --file main.rs

# Submit immediately
leetcode-runner-cli fast-submit --file main.rs
```

All commands accept `--help`. Subcommands also accept `-h`.

## Authentication

Run `leetcode-runner-cli auth` to verify the current session or open the interactive
LeetCode sign-in window. Email/password, GitHub, and Google sign-in flows are supported
when they are available through LeetCode.

The session cookies `LEETCODE_SESSION` and `csrftoken` are stored in the OS keyring.
Non-sensitive configuration is stored as `config.json`:

| Platform | Config directory |
| :------- | :--------------- |
| Linux | `~/.config/leetcode-runner-cli/config.json` |
| macOS | `~/Library/Application Support/com.dvishal485.leetcode-runner-cli/config.json` |
| Windows | `%APPDATA%\dvishal485\leetcode-runner-cli\config\config.json` |

Authentication commands:

```bash
leetcode-runner-cli auth -l                       # Force a fresh browser login
leetcode-runner-cli auth -s                       # Show session and scheduler status
leetcode-runner-cli auth -r                       # Verify or refresh the session
leetcode-runner-cli auth -o                       # Remove secrets and browser data
leetcode-runner-cli auth -b /path/to/chrome
leetcode-runner-cli auth -e                       # Enable OS-native periodic refresh
leetcode-runner-cli auth -d                       # Disable periodic refresh
```

Auto-refresh uses a systemd user timer on Linux, launchd on macOS, or Task Scheduler
on Windows. The default refresh interval is three days.

See [Authentication](docs/authentication.md) for storage, browser, and logout details.

## Commands

The top-level command form is:

```text
leetcode-runner-cli [COMMAND] [OPTIONS]
```

| Command | Alias | Description | Options |
| :------ | :---- | :---------- | :------ |
| `auth` | `a` | Authenticate and manage the stored session | `-l, --login`, `-s, --status`, `-r, --refresh`, `-o, --logout`, `-b PATH, --browser PATH`, `-e, --enable-auto-refresh`, `-d, --disable-auto-refresh` |
| `daily-challenge` | `d` | Fetch today's daily challenge | `-n, --no-code-save` |
| `question` | `q` | Fetch a question by number, title slug, or LeetCode URL | `[QUESTION]`, `-n, --no-code-save` |
| `run` | `r` | Execute code with default or custom testcases | `-f FILE, --file FILE`, `-t FILE, --testcase-file FILE`, `-d, --download-testcases` |
| `submit` | `s` | Run testcases, then submit if all pass | `-f FILE, --file FILE`, `-t FILE, --testcase-file FILE`, `-d, --download-testcases` |
| `fast-submit` | `fs` | Submit without a testcase run | `-f FILE, --file FILE` |
| `pack` | `p` | Pack the solution, question description, and testcases | `-f FILE, --file FILE`, `-t FILE, --testcase-file FILE`, `-s, --strip-code`, `-c, --code-only` |
| `completions` | `comp` | Generate shell completion scripts | `[SHELL]` (`bash`, `elvish`, `fish`, `powershell`, `zsh`) |

`-h, --help` and `-V, --version` are available where applicable. Positional
arguments such as `[QUESTION]` and `[SHELL]` are completed as values, not options.

## Solution files

For `run`, `submit`, `fast-submit`, and `pack`, pass `--file` or run the command from
a directory containing the solution:

```bash
leetcode-runner-cli run --file src/main.rs
leetcode-runner-cli submit --file src/main.rs
```

When `--file` is omitted, the CLI scans the current directory for supported source
files. It prefers a file whose name starts with `main`; otherwise it uses the first
supported file found.

### Problem link

The source file must contain a LeetCode problem URL in a comment:

```text
// https://leetcode.com/problems/two-sum/
```

The title slug is used to identify the problem. Both full URLs and the title slug
are accepted by `question`.

### Solution delimiters

Commands executing or submitting code extract only the solution section marked with
`#LCSTART` and `#LCEND` where present.

```rust
// https://leetcode.com/problems/two-sum/

struct Solution;

// #LCSTART
impl Solution {
    pub fn two_sum(nums: Vec<i32>, target: i32) -> Vec<i32> {
        // solution
        vec![]
    }
}
// #LCEND

fn main() {
    // Optional local driver code
}
```

- If `#LCSTART` is missing, extraction begins at the beginning of the file.
- If `#LCEND` is missing, extraction continues to the end of the file.
- If neither delimiter exists, the entire file is sent.
- Content after `#LCEND` is excluded.

When `question` or `daily-challenge` saves boilerplate code, delimiters and the problem
link are prepared automatically. Use `--no-code-save` to skip code generation.

## Testcases

Without `--testcase-file`, the CLI reads or creates `testcase.txt` in the current
directory. Downloaded testcase files include a question identifier and are reused when
running that same question. Existing testcase files without an identifier are treated
as custom input and are not modified unless `--download-testcases` is specified.

```bash
leetcode-runner-cli run
# Creates testcase.txt and runs the example testcases

# Force-refresh defaults, optionally choosing the output file
leetcode-runner-cli run --download-testcases
leetcode-runner-cli run --download-testcases --testcase-file cases.txt
```

To provide custom cases, create a file containing argument values in LeetCode's
newline-separated format. For example, a two-argument problem might use:

```text
[2,7,11,15]
9
```

Use each argument on a separate line and provide all required arguments for a single
case. Separate multiple testcase cases as required by LeetCode's
`data_input` format.

```bash
leetcode-runner-cli run --testcase-file testcase.txt
leetcode-runner-cli submit --testcase-file testcase.txt
```

If a selected testcase path does not exist, the CLI creates it with the question's
default examples. Use `-d`/`--download-testcases` to refresh examples in the selected
file. Matching downloaded files are reused even when `--testcase-file` is omitted.

## Fetching questions

```bash
# By question number
leetcode-runner-cli q 875
leetcode-runner-cli question "#875"

# By title slug
leetcode-runner-cli question koko-eating-bananas

# By URL
leetcode-runner-cli question https://leetcode.com/problems/koko-eating-bananas/

# Today's daily challenge
leetcode-runner-cli daily-challenge

# Fetch the HTML without generating boilerplate code
leetcode-runner-cli question koko-eating-bananas --no-code-save
leetcode-runner-cli daily-challenge --no-code-save
```

Fetched question HTML is saved as `<question-id>-<title-slug>.html` (or
`daily_challenge.html` for the daily challenge) and opened in the default browser.

## Packing solutions

```bash
leetcode-runner-cli pack --file src/main.rs
```

Packing creates a directory named `<question-id>-<problem-slug>`. It contains a
solution file named `main.<extension>` by default (a copy of the complete source file)
and a `README.md` containing the problem description. A testcase file supplied with
`-t` is included; otherwise, `testcase.txt` is included only when its question
identifier matches. Use `--strip-code` to save only the extracted solution instead of
the complete source file. Use `--code-only` to include only the source file, without a
README or testcase file. If `main.<extension>` already exists in the pack directory,
the source file's original name is preserved instead:

```bash
leetcode-runner-cli pack --file src/main.rs --testcase-file cases.txt
leetcode-runner-cli pack --file src/main.rs --strip-code
leetcode-runner-cli pack --file src/main.rs --code-only
```

## Supported languages

| Language | File extension | LeetCode language ID |
| :------- | :------------- | :------------------- |
| Rust | `.rs` | `rust` |
| Python 3 | `.py` | `python3` |
| C++ | `.cpp` | `cpp` |
| Java | `.java` | `java` |
| C | `.c` | `c` |
| JavaScript | `.js` | `javascript` |
| Go | `.go` | `go` |
| Kotlin | `.kt` | `kotlin` |
| Swift | `.swift` | `swift` |
| TypeScript | `.ts` | `typescript` |
| C# | `.cs` | `csharp` |
| Ruby | `.rb` | `ruby` |
| Scala | `.scala` | `scala` |
| PHP | `.php` | `php` |
| Racket | `.rkt` | `racket` |
| Erlang | `.erl` | `erlang` |
| Elixir | `.ex` | `elixir` |
| Dart | `.dart` | `dart` |

Language support is implemented in
[`src/file_parser/language.rs`](src/file_parser/language.rs).

## Troubleshooting

### Authentication or keyring errors

On Linux, ensure a Secret Service provider is installed, running, and unlocked. Re-run
authentication with `leetcode-runner-cli auth --login` after fixing keyring or browser
configuration.

### Browser not detected

Save an explicit Chromium-compatible executable path:

```bash
leetcode-runner-cli auth --browser /absolute/path/to/browser
```

### Invalid or missing problem link

Add the full LeetCode problem URL to a comment in the source file before running,
submitting, or packing:

```text
// https://leetcode.com/problems/two-sum/
```

## Contributing

Issues and pull requests are welcome.

```bash
git clone https://github.com/dvishal485/leetcode-runner-cli.git
cd leetcode-runner-cli
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features
```

## Documentation

- [Usage guide](docs/usage.md)
- [Authentication guide](docs/authentication.md)

## License

Licensed under the [Apache License 2.0](LICENSE).
