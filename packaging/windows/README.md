# Windows builds

Upstream GPUI 0.3.0 compiles its Windows shaders with `fxc` on the build
host, so Windows binaries must be built on Windows (the release workflow
uses `windows-latest` / `windows-11-arm` runners). Cross-compiling from
macOS is no longer supported: the former vendored GPUI patches that enabled
it were dropped when Moeka moved to the official GPUI release.

`make windows` (Windows hosts) produces self-contained executables with embedded UI assets, application icons, and manifests:

```text
dist/Moeka-windows-x86_64.zip
dist/Moeka-windows-arm64.zip
```

## Setup

```sh
cargo install cargo-xwin
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc

BIN="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | awk '/^host:/{print $2}')/bin"
ln -sf "$BIN/llvm-ar" ~/.cargo/bin/llvm-lib
ln -sf "$BIN/rust-lld" ~/.cargo/bin/lld-link

make windows
```

`cargo-xwin` downloads and caches the MSVC CRT and Windows SDK on first use. Native Windows builds use MSVC Build Tools, the Windows SDK, and `fxc.exe`.

## Build maintenance

- GPUI compiles shaders with `fxc` on native Windows builds.
- `build.rs` generates icon/manifest resources directly and embeds assets in a single indexed blob. Disk assets take precedence during development.
- Moeka disables GPUI's `windows-manifest` feature to keep one application manifest. Its own manifest supplies per-monitor DPI, UTF-8, and Common Controls v6; native tests inspect the linked resource.
- `xwin-shims/` adapts ARM64 compiler flags for `ring` and assembly preprocessing for `psm`. `make windows` adds the shims to `PATH`.
- Review these adaptations when upgrading GPUI or build dependencies.

## Install (per-user script)

`install.ps1` installs without administrator rights: it copies `Moeka.exe`
(and `moeka.ico` when present) to `%LOCALAPPDATA%\Programs\Moeka`, writes
an `uninstall.ps1` there, registers an entry under Settings > Apps
(`HKCU\...\Uninstall\Moeka`), and creates a Start Menu shortcut.

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
# or from a release zip / explicit exe:
powershell -ExecutionPolicy Bypass -File .\install.ps1 -SourceExe C:\path\to\Moeka.exe
```

With no `-SourceExe` and no `Moeka.exe` next to the script, it downloads
the latest release zip (`Moeka-windows-<arch>.zip`) from GitHub
(`-Repo` overrides the `owner/repo`). Uninstall via Settings > Apps or by
running `uninstall.ps1` in the install directory.

## Native verification

Run both executables on Windows; a Windows 11 ARM VM can also test x64 through emulation.

Taskbar previews and Alt+Tab represent real application windows, not individual
editor tabs. Check that each window's system title follows its focused document
(including Markdown heading and filename), dirty/saved state, tab and split-pane
changes, workspace switches, and interface language. Settings and help tabs
should use their tab titles; an empty window uses the application name.
Opening more tabs in one window must not add taskbar previews.

See [development and release guidance](../../AGENTS.md).
