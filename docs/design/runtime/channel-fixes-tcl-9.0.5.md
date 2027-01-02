# Channel fixes of Tcl 9.0.5 and the runtimes

Tcl 9.0.5 repaired faults in sockets, channels, file events, `zipfs` and
compression. This audit says which of them concern `tclvm` (`rust/tcl-vm`) and
the standalone runtime (`runtime/rust`, also the WASM build), and which wait
for a feature that is not there yet. The reference is the change list of 9.0.5;
each ticket number below opens as `https://core.tcl-lang.org/tcl/tktview/<number>`.

## What the runtimes have

| Part | `tclvm` | standalone | Tested by |
| --- | --- | --- | --- |
| Files, line endings, encodings, `eof`, `tell` and `seek` | yes | yes | `issue_2750_a`, `channel_*` |
| Closing one side of a channel | yes | yes | `issue_2750_a`, `disk_channel_sides` |
| `exec` and command pipelines | yes | no processes | `issue_2750_b`, `disk_open_pipelines`, `disk_exec_pipelines` |
| Channels shared between interpreters | yes | yes | `interp_channels` |
| `-blocking 0` | stored, no effect | stored, no effect | [#3790] |
| `socket`, `fileevent`, `fcopy` | no | no | [#3790] |
| `chan create`, `chan push`, `chan pipe` | no | no | [#3791] |
| `zipfs` | no | no | [#3792] |
| `zlib` on whole values | no | yes | unit tests in `cmd_zlib.rs`, [#3793] |
| `zlib stream`, `zlib push`, `gzip` headers | no | no | [#3793] |

The named tests are scripts in `rust/tcl-vm/tests/data/tclsh_parity`. Both
runtimes must print what `tclsh` 8.4, 8.5, 8.6, 9.0 and 9.1 print for them.

## The fixes

### Line endings and closing one side

| Fix | Applies |
| --- | --- |
| 4c5a98: `gets` with `-translation auto` merged lines after a return at the end of a read | Already right for blocking channels. The non-blocking case waits for [#3790]. |
| 2b6b0a: writes accepted after a non-blocking `chan close $c write` | Already right: both runtimes refuse the write at once in every release. Background writes wait for [#3790]. |
| 386563: writing beyond the file size limit killed the process | Repaired in `tclvm`, `run_script` and `tcl-debug`, for every release ([#3806]). C before 8.6.19 and in 9.1.0 is still killed. |
| 21dbc6: `exec` hung when standard input and output were closed | Already right in `tclvm`. |

The comparison with `tclsh` found four faults of our own, now repaired:

- With `-translation crlf`, `gets` ended a line at the pair in `\r\r\n`. C
  skips the character after a lone return, so that pair ends no line.
- With `-translation crlf`, a counted `read` that returned a final return did
  not notice the end of the file.
- `flush` accepted a channel that is not open for writing.
- `zlib` errors of the standalone runtime had no `errorCode`, and input that
  stops early was reported as `data error`.

### Sockets, file events and `fcopy`

All of these wait for [#3790].

| Fix | Subject |
| --- | --- |
| d22dc7, 59e7e7 | `socket -async` that connects or fails at once |
| 49538c | waiting for a file could return early |
| 7aa8fd | the `epoll` notifier after an error |
| 7b4a81 | `fcopy` on macOS |
| 0c1e91, 05b158 | the `http` package |

### Reflected channels

Both wait for [#3791]: d48728 (a blocking `gets` through a reflected
transformation) and 815e24 (moving a channel to another thread).

### `zipfs`

Both wait for [#3792]: 4676f5 (`glob -dir .` in an archive) and 0654ce (file
events on a channel of an archive). 9336f1 concerns Tcl's own build.

### Compression

Tcl links the C library zlib, updated to 1.4.0 in 9.0.5. The standalone runtime
uses `flate2` on `miniz_oxide`, which is written in Rust, so neither that
update nor its repairs apply. 1b803e, a read one byte beyond the input in
`Tcl_ZlibInflate`, can't happen there, because the input is a checked slice.

Input that stops early is a `stream error`, as in 9.0.5. The other releases
still read that byte, 9.1.0 included, so depending on what follows in memory
they report `data error` or accept the input. The runtime doesn't copy that.

The compressed bytes may differ from those of Tcl. What counts is that each
side unpacks what the other wrote.

### Not applicable

f10d91, 91c9bc and 06f19c concern Windows consoles, files and socket threads in
C. e99187, dbf988, 5350f3 and 81cb2b change tests only, and 7b0e69 the manual.

## Differences kept on purpose

- Upstream's 4c5a98 and 2b6b0a are in 9.0.5 and not in 9.1.0. The runtimes
  behave as 9.0.5 in every release.
- After a refused `close $f write` on a file opened for reading and writing,
  9.0.5 also refuses later writes, a side effect of 2b6b0a. The runtimes leave
  the channel as it was, like 9.1.0.
- After a non-blocking `read` of a whole file, C from 8.6 on reports `eof` only
  with the next read. The runtimes report it at once, since they ignore
  `-blocking 0`.
- `tclvm`, `run_script` and `tcl-debug` catch the signal as they start
  (`tcl_host_native::report_oversized_writes`). The libraries don't, so a
  program that embeds a runtime decides for itself.
- C notices the end of a file one read earlier after a final return when
  `-buffersize` is 1.

[#3790]: https://github.com/bitwisecook/tcl-lsp/issues/3790
[#3791]: https://github.com/bitwisecook/tcl-lsp/issues/3791
[#3792]: https://github.com/bitwisecook/tcl-lsp/issues/3792
[#3793]: https://github.com/bitwisecook/tcl-lsp/issues/3793
[#3806]: https://github.com/bitwisecook/tcl-lsp/issues/3806
