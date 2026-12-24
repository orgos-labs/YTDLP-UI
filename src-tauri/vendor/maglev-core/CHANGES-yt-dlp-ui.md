# What yt-dlp UI changed in this copy

This folder is `native/maglev-core` from [Maglev](https://github.com/Kaos599/Maglev) by Harsh Dayal (Kaos599) and
contributors, commit `7148be44ba77cec3b0fb4d9a60d6e3652b7a110d`, licensed GPL-3.0-only (see `LICENSE`).

Changed on 2026-12-24 so it builds and runs on Windows inside a desktop app:

- `src/os_file.rs` (new): positioned reads and writes, disk-full errors and file times for Windows and Unix.
- `src/takeover.rs`, `src/http_dl/driver/existing_run.rs`, `src/mp3.rs`, `src/mp4_tags.rs`, `src/ogg_opus.rs`,
  `src/lyrics_tags.rs`: use `os_file` in place of Unix-only calls.
- `src/http_dl/driver.rs`: reads free disk space on Windows.
- `src/source.rs`: accepts Windows paths to `.torrent` files.
- `vendor/librqbit/src/storage/filesystem/fs.rs`: opens files you chose to skip on Windows before writing the bytes
  they share with a chosen file. Without this, picking some files of a torrent failed.
- `src/lib.rs`, `Cargo.toml`: the Android bridge (`jni-bridge`) and the browser ad blocker (`ad-filters`) are optional
  and off. The `[patch.crates-io]` entries moved to the app's own `Cargo.toml`, where Cargo reads them.
- Left out: `Cargo.lock`, `rust-toolchain.toml`, and librqbit's `examples/` and `resources/`.

`vendor/librqbit` and `vendor/librqbit-core` are Maglev's patched copies of [rqbit](https://github.com/ikatson/rqbit)
by Igor Katson (Apache-2.0). Maglev's patch notes are in `vendor/librqbit/MAGLEV_PATCH.md`.
