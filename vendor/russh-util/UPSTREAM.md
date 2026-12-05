# russh-util

This is the crates.io `russh-util` 0.52.0 source with the upstream
[chrono removal](https://github.com/warp-tech/russh/commit/ec0d9a9960a0edc4f0db6f0c217408dde6ff55db)
backported. It replaces the WebAssembly clock with `web-time`; native behaviour
is unchanged. Remove this patch when a crates.io release includes that fix.
The original project is distributed under the Apache License 2.0 in LICENSE.txt.
