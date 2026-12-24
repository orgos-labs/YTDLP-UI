# Third-party code in yt-dlp UI

## Maglev

Copyright (C) Harsh Dayal (Kaos599) and the Maglev contributors. https://github.com/Kaos599/Maglev

`src-tauri/vendor/maglev-core` is a modified copy of Maglev's `native/maglev-core`, commit
`7148be44ba77cec3b0fb4d9a60d6e3652b7a110d`, under the GNU General Public License, version 3 only (see `LICENSE`).
The changes and their date are listed in `src-tauri/vendor/maglev-core/CHANGES-yt-dlp-ui.md`.

## rqbit (librqbit, librqbit-core)

Copyright Igor Katson. https://github.com/ikatson/rqbit

Patched by Maglev, and in one place by this project. Licensed under Apache-2.0. The license is in
`src-tauri/vendor/maglev-core/vendor/librqbit/LICENSE`, and the patches are listed in `MAGLEV_PATCH.md` beside it.

## LAME

Part of Maglev's engine through the `mp3lame-sys` crate. LGPL-2.0-or-later. https://lame.sourceforge.io

## yt-dlp GUI

https://github.com/imsyy/yt-dlp-gui

Adapted in `src-tauri/src/cookies.rs`, `src-tauri/src/progress.rs` (clip progress) and `src/lib/text.ts` (codec names,
file name patterns).

    MIT License
    
    Copyright (c) 2026 imsyy
    
    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:
    
    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.
    
    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE.

## Programs the app downloads

yt-dlp (Unlicense), FFmpeg (GPL) and Deno (MIT) are separate programs. The app downloads them from their official
releases when you ask it to. They are not part of this repository.
