# Blank on Linux

`package.sh --binary <path to blank> --version <version> --arch <x86_64|aarch64> --out <folder>`
packs a built program as `Blank-<version>-linux-<arch>.AppImage`.

The AppImage carries `usr/bin/blank`, Blank's 512 px icon, a desktop entry and the notices under
`usr/share/doc/blank/`. Its runtime is
AppImage's type-2 runtime release 20251108, which links FUSE 3 into itself, so it does not need
the old `libfuse2`. It starts without `--appimage-extract-and-run`. Blank writes its own menu
entry and icon on every start from an AppImage into `$XDG_DATA_HOME` (`~/.local/share`):
`applications/dev.blank.app.desktop` and `icons/hicolor/512x512/apps/dev.blank.app.png`.

The packer downloads appimagetool 1.9.1 and that runtime, each checked against the SHA-256
written in the script.

Blank is built on Ubuntu 22.04, the oldest Ubuntu GitHub's machines offer for both kinds of
computer, so its oldest C library requirement is glibc 2.35.

## Shared libraries

`ldd` on the built program lists the libraries it takes from the system. The table says what
each is and what the AppImage does about it.

| library | what it is | in the AppImage |
|---|---|---|
| `libc.so.6`, `libm.so.6`, `libgcc_s.so.1`, `ld-linux-*.so.*` | the C library and its compiler runtime | never packed |
| `libssl.so.3`, `libcrypto.so.3` | OpenSSL, for https | packed; older systems may only have OpenSSL 1.1 |
| `libxkbcommon-x11.so.0`, `libxcb-xkb.so.1` | X11 keyboard maps | packed; a bare Ubuntu 24.04 does not have `libxkbcommon-x11-0` |
| `libxkbcommon.so.0` | keyboard maps on Wayland and X11 | not packed; every desktop has it |
| `libxcb.so.1` and its `libXau`, `libXdmcp`, `libbsd`, `libmd` companions | X11 connection support | not packed; a normal desktop has it |
| `libwayland-client.so.0` | loaded from the system on a Wayland desktop | never packed |
| `libvulkan.so.1`, Vulkan drivers, `libEGL.so.1`, `libGL.so.1` | graphics drivers | never packed; the system supplies them |

Blank draws through Vulkan (or EGL) and connects to the display at run time, so its graphics
and display drivers are not in the program's direct library list; they stay on the system.
Fonts also come from the system: Blank reads font files itself and links neither fontconfig
nor freetype.
