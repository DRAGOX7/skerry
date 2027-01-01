#!/bin/bash
# Builds with Rust's gnullvm target. LINKER: a clang for x86_64-w64-windows-gnu (Windhawk's own compiler folder has one).
cd "$(dirname "$0")" && PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="${LINKER:-C:/Program Files/Windhawk/Compiler/bin/clang++.exe}" exec cargo "${1:-build}" --release "${@:2}"
