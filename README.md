# yt-dlp UI

A desktop app for Windows, macOS and Linux for downloading videos, music, files and torrents. Paste a link, pick a quality, press Download.

Videos and music come through [yt-dlp](https://github.com/yt-dlp/yt-dlp). Files and torrents come through the engine of [Maglev](https://github.com/Kaos599/Maglev). Every yt-dlp option is still there, under Settings > Advanced.

Built with Tauri 2, Rust, React and TypeScript.

## Run it

You need Node 22+, pnpm, Rust, and what [Tauri needs for your system](https://v2.tauri.app/start/prerequisites/) (on Windows, the Visual Studio C++ build tools).

```powershell
pnpm install
pnpm tauri dev
```

Build the installer (written to `src-tauri/target/release/bundle`):

```powershell
pnpm tauri build
```

yt-dlp, ffmpeg and Deno are found on PATH, or installed from the app's Settings, under Updates. On macOS and Linux you install ffmpeg yourself, for example with `brew install ffmpeg` or your package manager.

## Browser extension

The `extension` folder holds "Send to yt-dlp UI", built with [WXT](https://wxt.dev) for Chrome, Edge, Brave and Firefox. A button sends the page you're on to the app, and right-clicking a link sends that link. It can't read pages, cookies or history: it asks only for the current tab when you click, the right-click menu, and talking to this app.

To use it, open the app's Settings > Browser extension and follow the two steps there.

```powershell
pnpm extension
```

builds it for every browser into `extension/dist`. The app's own build does this too. While working on it, `pnpm --dir extension dev` or `pnpm --dir extension dev:firefox` opens a browser that reloads on every change.

### Keeping it in Firefox

Firefox only keeps extensions that Mozilla has signed. Signing is free and doesn't make the extension public:

1. Run `pnpm --dir extension zip`.
2. Sign in at [addons.mozilla.org/developers](https://addons.mozilla.org/developers/), press Submit a New Add-on and choose "On your own".
3. Upload the Firefox zip from `extension/dist`. If it asks for the source code, upload the sources zip next to it.
4. Download the signed `.xpi` file and open it in Firefox.

### How a link reaches the app

There is no open port. The browser starts the app's program with [native messaging](https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging) and passes it one link. That copy checks the link, leaves it in the app's `inbox` folder, opens the app or brings it forward, and ends. Only this extension's ids are allowed, and only web and magnet links are accepted.

## Test it

```powershell
pnpm typecheck
pnpm extension
pnpm test
pnpm --dir extension test
cd src-tauri; cargo test -- --include-ignored
```

The ignored tests download real files with yt-dlp from a server on your own computer. They need yt-dlp, ffmpeg and Deno on PATH. The torrent test shares a small made-up torrent between two copies of the engine on your network.

## How it fits together

| File | Job |
|---|---|
| `src-tauri/src/process.rs` | Starts yt-dlp as a group, so stopping it also stops ffmpeg |
| `src-tauri/src/progress.rs` | Tells yt-dlp to print JSON progress lines, and parses them |
| `src-tauri/src/args.rs` | Turns choices into arguments. Passwords go through stdin |
| `src-tauri/src/catalog.rs` | Reads every option and site from yt-dlp itself |
| `src-tauri/src/probe.rs` | Asks yt-dlp what a link is |
| `src-tauri/src/maglev.rs` | Runs Maglev's engine for torrents and files |
| `src-tauri/src/cookies.rs` | Checks pasted cookies |
| `src-tauri/src/browser.rs` | Receives links from the browser extension |
| `src-tauri/src/queue.rs` | Runs, stops, resumes and saves downloads |
| `src-tauri/src/tools.rs` | Finds, installs and updates the programs, checking their checksums |
| `src-tauri/src/errors.rs` | Explains yt-dlp's errors in plain words |
| `src-tauri/vendor/maglev-core` | Maglev's engine, with [what was changed](src-tauri/vendor/maglev-core/CHANGES-yt-dlp-ui.md) |
| `src/lib/settings.ts` | Every everyday setting, described once. Pages, search, presets and resets are drawn from it |
| `src/stores` | Window state: settings and queue, pasted links |
| `src/components` | The window itself |

To add an everyday setting, add one entry to `src/lib/settings.ts`. If it stands for a single yt-dlp option, use `flag` or `flagValue`, and it stays in step with the Advanced page by itself.

The app stores its settings, queue and tools in a folder called `com.ytdlpui.desktop`: in `%LOCALAPPDATA%` on Windows, `~/Library/Application Support` on macOS and `~/.local/share` on Linux.

Torrents share what you have with other people while they download. Only download and share what you have the right to.

## Builds on GitHub

`.github/workflows/build.yml` tests and builds everything on GitHub's computers:

| Part | Files |
|---|---|
| Windows | `.exe` installer |
| macOS | `.dmg` for Apple and Intel Macs |
| Linux | `.deb`, `.rpm` and `.AppImage` |
| Browser extension | zips for Chrome, Edge and Brave, for Firefox, and the source zip Mozilla asks for |

It runs on every push to `main` and every pull request, and from the Actions tab with "Run workflow". The files are at the bottom of each run's page.

To prepare a release, set the same version in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `extension/package.json`, then push a matching tag:

```powershell
git tag v0.3.0
git push origin v0.3.0
```

That makes a draft release with all the files and their checksums. Look it over on GitHub and press Publish.

The apps aren't signed with a paid certificate, so Windows shows a SmartScreen warning, and macOS blocks the first start until you allow it in System Settings > Privacy & Security.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org), such as `feat: add a dark theme` or `fix: keep the queue after a crash`.

## Credits

- [Maglev](https://github.com/Kaos599/Maglev) by Harsh Dayal (Kaos599) and contributors, GPL-3.0. Its engine, `maglev-core`, is included and does the torrent and file downloads.
- [yt-dlp GUI](https://github.com/imsyy/yt-dlp-gui) by imsyy, MIT. File name checks, format names, clip progress and cookie checks are adapted from it.
- [yt-dlp](https://github.com/yt-dlp/yt-dlp), [rqbit](https://github.com/ikatson/rqbit), [FFmpeg](https://ffmpeg.org) and [Deno](https://deno.com).

Full notices are in [THIRD-PARTY.md](THIRD-PARTY.md).

## License

GPL-3.0-only, because the app includes Maglev's engine. If you share the app, you also have to offer its source code under the same license.
