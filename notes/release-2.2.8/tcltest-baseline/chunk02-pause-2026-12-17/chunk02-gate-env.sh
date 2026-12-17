chunk02_tool_root=/workspace/tcl-lsp-chunk02-candidate/tmp
chunk02_native_root=/workspace/tcl-lsp-chunk02-native/tmp
export PATH="$chunk02_tool_root/node26/bin:/workspace/.cargo/bin:/workspace/.local/bin:$chunk02_native_root/native-bin:$PATH"
export RUSTUP_HOME=/workspace/.rustup CARGO_HOME=/workspace/.cargo CARGO_PROFILE_TEST_DEBUG=0 CARGO_BUILD_JOBS=2
export UV_CACHE_DIR="$chunk02_tool_root/uv-cache" UV_TOOL_DIR="$chunk02_tool_root/uv-tools" UV_PYTHON_INSTALL_DIR="$chunk02_tool_root/uv-python"
export COREPACK_HOME="$chunk02_tool_root/corepack" npm_config_cache="$chunk02_tool_root/npm-cache" NODE_USE_ENV_PROXY=1 COREPACK_DEFAULT_TO_LATEST=0
export TCL_TOMMATH_DIR="$chunk02_native_root/native-sources/tcl9.0.5/libtommath"
export TCL_LSP_TCLSH90="$chunk02_native_root/native-bin/tclsh9.0"
source scripts/dev/agent-build-env.sh
