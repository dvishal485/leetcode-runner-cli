# Authentication

LeetCode Runner CLI uses a Chromium-based browser for interactive sign-in and stores
session cookies in the operating system keyring.

Authentication options support these short forms:

| Short | Long | Purpose |
| :---- | :--- | :------ |
| `-l` | `--login` | Start a fresh interactive login |
| `-r` | `--refresh` | Refresh the stored session silently |
| `-s` | `--status` | Show authentication and scheduler status |
| `-o` | `--logout` | Clear stored credentials and browser data |
| `-b PATH` | `--browser PATH` | Set the Chromium-based browser executable |
| `-e` | `--enable-auto-refresh` | Enable periodic session refresh |
| `-d` | `--disable-auto-refresh` | Disable periodic session refresh |

## Sign in

```bash
leetcode-runner-cli auth
```

The command verifies an existing session first. If none is valid, it opens a small
Chromium login window. Cookie extraction completes after a successful LeetCode sign-in,
including supported GitHub or Google OAuth flows.

To always start a fresh login and replace the existing CLI session:

```bash
leetcode-runner-cli auth --login
```

## Session status

```bash
leetcode-runner-cli auth --status
```

Status output includes the username, keyring state, cookie expiry, last verification,
configured browser, auto-refresh setting, and config file path.

## Stored data

Two types of data are stored:

- `LEETCODE_SESSION` and `csrftoken` are stored in the OS keyring.
- Non-sensitive browser, username, expiry, verification, and refresh settings are
  stored in `config.json`.

Browser profile data is stored separately in OS application data directories.

The `config.json` locations are:

| Platform | Path |
| :------- | :--- |
| Linux | `~/.config/leetcode-runner-cli/config.json` |
| macOS | `~/Library/Application Support/com.dvishal485.leetcode-runner-cli/config.json` |
| Windows | `%APPDATA%\dvishal485\leetcode-runner-cli\config\config.json` |

## Browser configuration

The CLI detects Chrome, Chromium, Brave, and Edge automatically. To use another
compatible executable:

```bash
leetcode-runner-cli auth --browser /absolute/path/to/browser
```

The selected path is saved in `config.json` for future browser sessions.

## Session refresh

Verify or refresh the stored cookies silently:

```bash
leetcode-runner-cli auth --refresh
```

If no valid session exists, this command reports that interactive login is required.

Enable periodic OS-native refresh:

```bash
leetcode-runner-cli auth --enable-auto-refresh
```

Disable it with:

```bash
leetcode-runner-cli auth --disable-auto-refresh
```

The default interval is three days. On Linux the scheduler is a systemd user timer;
on macOS it is a launchd agent; on Windows it is a Task Scheduler task.

## Logout

```bash
leetcode-runner-cli auth --logout
```

Logout removes stored session secrets, browser profile data, and the configured
automatic refresh task.
