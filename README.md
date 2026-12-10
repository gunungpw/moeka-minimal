# Moeka

Moeka is a local-first Markdown editor built with Rust and GPUI for macOS, Windows, and Linux.

[Website](https://moeka.app) · [Download](https://github.com/MoekaProject/moeka/releases) · [User guide](docs/help-en.md)

![Moeka Project](https://moeka.app/images/website.png)

## Features

- **GPU-powered performance**: a native Rust + GPUI editor supporting 120Hz displays, with on-demand rendering and background indexing. Actual frame rates depend on hardware and document workload.
- **Rich Markdown, live**: Edit, Reading, and Source modes with tables, task lists, Markdown formatting. Source mode shares Markdown formatting commands and syntax assistance while keeping markup visible.
- **Powerful editing**: multiple cursors, regex search, a command palette, tabs, split panes, outlines.
- **Local-first knowledge**: keep notes in one folder, with Wiki links and attachments, full-text search, autosave, session recovery, and persistent undo.
- **One notes folder**: Moeka remembers a single folder root; its file tree, starred files, and search stay scoped to it. Tabs, split panes, and unsaved edits restore on restart, and each folder's FileTree selection and scroll position are preserved.
- **Markdown export**: save or copy a document as Markdown.
- **A personal writing space**: expressive themes, flexible typography, multilingual UI, and a focused minimal mode.

## Install on macOS

For the macOS app via Homebrew:

```sh
brew tap --custom-remote MoekaProject/moeka https://github.com/MoekaProject/moeka
brew install --cask moekaproject/moeka/moeka
```

## Build from source

Install [rustup](https://rustup.rs/), use the project's Rust toolchain, and prepare your platform:

| Platform | Build dependencies                                                                                                      |
| -------- | ----------------------------------------------------------------------------------------------------------------------- |
| macOS    | Xcode, command-line tools, macOS SDK, Metal toolchain                                                                   |
| Windows  | MSVC Build Tools, Windows SDK, `fxc.exe`                                                                                |
| Linux    | C/C++, Clang, CMake, pkg-config, and development libraries for ALSA, fontconfig, OpenSSL, Vulkan, Wayland, XCB, and XKB |

```sh
git clone https://github.com/MoekaProject/moeka.git
cd moeka
cargo run --release --locked
```

The first build downloads locked dependencies.

See the [Windows](packaging/windows/README.md) and [Linux](packaging/linux/README.txt) guides for platform setup.

## Contributing

Code, documentation, translations, and bug reports are welcome. Read [AGENTS.md](AGENTS.md) for contribution and verification guidelines. Write issue and pull-request titles and descriptions in English.

## License

Moeka's original code is licensed under **GPL-3.0-or-later**; see [LICENSE](LICENSE).

Third-party code, icons, fonts, data, and trademarks retain their respective terms. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for attribution and distribution requirements.
