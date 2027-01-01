#!/bin/bash
# Builds with Rust's gnullvm target. LINKER: a clang for x86_64-w64-windows-gnu (Windhawk's own compiler folder has one).
# The program would hold the folders it was built in, and with them your user name: they get plain names instead.
cd "$(dirname "$0")"
plain=$'\x1f'; flags="--remap-path-prefix=$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")=cargo${plain}--remap-path-prefix=$(cygpath -w "${RUSTUP_HOME:-$HOME/.rustup}")=rustup${plain}--remap-path-prefix=$(cygpath -w "$PWD")=skerry"
PATH="$HOME/.cargo/bin:$PATH" CARGO_ENCODED_RUSTFLAGS="$flags" CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="${LINKER:-C:/Program Files/Windhawk/Compiler/bin/clang++.exe}" exec cargo "${1:-build}" --release "${@:2}"
