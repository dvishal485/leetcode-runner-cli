# Usage guide

This guide describes the command-line workflows provided by LeetCode Runner CLI.

## Authenticate

Before fetching or submitting anything, authenticate once:

```bash
leetcode-runner-cli auth
```

Use `leetcode-runner-cli auth --status` at any time to inspect the session and
keyring state.

## Fetch a question

```bash
leetcode-runner-cli question two-sum
leetcode-runner-cli question https://leetcode.com/problems/two-sum/
leetcode-runner-cli daily-challenge
```

The question command saves an HTML description and, unless `--no-code-save` is set,
boilerplate code using the detected language. The daily-challenge command uses
`daily_challenge.html`; the named-question command uses
`<question-id>-<title-slug>.html`.

## Identify a source file

Pass `--file` explicitly:

```bash
leetcode-runner-cli run --file solutions/two-sum.rs
```

Or omit `--file` to search the current directory. The CLI prefers a file starting
with `main`, then falls back to the first recognized source file.

The source file must include a LeetCode URL and must use a supported extension.

## Select solution code

Place the LeetCode answer between language-appropriate comment delimiters:

```text
#LCSTART
#LCEND
```

The markers can be plain comment text. Text outside this range is ignored during
execution and submission. If only one marker is present, extraction extends to the
corresponding beginning or end of the file.

## Run testcases

Run LeetCode's example cases:

```bash
leetcode-runner-cli run
```

The CLI stores downloaded examples in `testcase.txt` with a question identifier and
reuses them on later runs of that question. An existing file without an identifier is
treated as custom input and is not modified automatically.

Run a custom testcase file:

```bash
leetcode-runner-cli run --testcase-file testcase.txt
```

The file contents use LeetCode's newline-separated argument format.

If the selected testcase file does not exist, it is created with the question's
default examples. Force a fresh download with `-d`/`--download-testcases`; when used
with `-t`, the selected file is replaced with the downloaded examples:

```bash
leetcode-runner-cli run -d
leetcode-runner-cli run -d -t cases.txt
```

## Submit

The test-first submission command runs the selected testcases and submits only when
they pass:

```bash
leetcode-runner-cli submit --file main.rs
```

To skip local/remote testcase execution and submit immediately:

```bash
leetcode-runner-cli fast-submit --file main.rs
```

## Pack

Create a problem directory containing the source solution and problem description:

```bash
leetcode-runner-cli pack --file main.rs
```

The directory is named `<question-id>-<title-slug>` and includes `main.<extension>`,
`README.md`, and optionally a testcase file. Pass `-t`/`--testcase-file` to include a
specific file; without it, `testcase.txt` is included only if its question identifier
matches. By default, `main.<extension>` is a copy of the complete source file,
including any content outside the marked solution. Use `-s`/`--strip-code` to save
only the extracted solution. Use `-c`/`--code-only` to pack only the source file,
without a README or testcase file. If `main.<extension>` already exists in the pack
directory, the source file's original name is preserved instead:

```bash
leetcode-runner-cli pack --file main.rs --testcase-file cases.txt
leetcode-runner-cli pack --file main.rs --strip-code
leetcode-runner-cli pack --file main.rs --code-only
```

## Shell completions

Generate completions for your shell (or omit the shell name to detect from `$SHELL`):

```bash
leetcode-runner-cli completions bash
leetcode-runner-cli completions zsh
leetcode-runner-cli completions fish
leetcode-runner-cli completions powershell
leetcode-runner-cli completions elvish
```

The generated scripts include visible command aliases and both short and long option
forms. To enable Bash completions in the current shell:

```bash
leetcode-runner-cli completions bash > leetcode-runner-cli.bash
source leetcode-runner-cli.bash
```

## Command reference

```bash
leetcode-runner-cli --help
leetcode-runner-cli run --help
leetcode-runner-cli submit --help
leetcode-runner-cli fast-submit --help
leetcode-runner-cli question --help
leetcode-runner-cli daily-challenge --help
leetcode-runner-cli pack --help
leetcode-runner-cli completions --help
```

Short options: `-f` selects a source file, `-t` selects a testcase file, `-d` refreshes
default run testcases, `-n` skips boilerplate generation, `-s` strips code outside the
solution delimiters when packing, and `-c` packs only the source file. Authentication
options are scoped to `auth`: `-l` (login), `-r` (refresh), `-s` (status), `-o`
(logout), `-b PATH` (browser), `-e` (enable auto-refresh), and `auth -d` (disable
auto-refresh).
