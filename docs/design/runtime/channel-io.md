# Channels in the two engines

TclVM (`rust/tcl-vm/src/cmd_chan.rs`) and the standalone runtime
(`runtime/rust/src/cmd_chan.rs`) each own their channel table and raw bytes.
What a channel does to those bytes has one owner, `tcl_cmd_core::channel`:
encodings, profiles, `-translation`, `-eofchar`, option values, open modes and
error wording, all by Tcl release.

## Input

`channel::read_characters` and `channel::read_line` turn raw bytes into what
`read` and `gets` return. The engine passes a function that appends bytes, and
keeps an `InputState` beside the channel for what one read leaves to the next.

| `-translation` | Line ending in the input |
|---|---|
| `auto` | `\r`, `\n` or `\r\n`, mixed as they come |
| `crlf` | `\r\n` only; a lone `\r` or `\n` stays as it is |
| `cr` | `\r`; a `\n` stays as it is |
| `lf`, `binary` | `\n`; a `\r` stays as it is |

A character count is taken after translation. A byte read only to tell `\r`
from `\r\n` goes back: a file moves its offset, and standard input keeps the
byte in the `InputState`. The `-eofchar` byte ends the input without being read,
so clearing the option lets the script read on from it. Before 9.0 a channel
open for writing writes its `-eofchar` when it closes.

## What the engines do not have

| Feature | TclVM | Runtime |
|---|---|---|
| Reading standard input | yes | no |
| Sockets, `chan create`, `chan push`, `chan pipe`, `chan postevent` | no | no |
| `chan copy`, `chan event` | no | no |
| Closing one side of a two-way channel | refused, as Tcl refuses it for a file | same |
| Zip filesystems | no | no |
| `zlib` | no | yes, through `flate2` with `miniz_oxide` |

A `chan` subcommand an engine lacks is still listed by the ensemble, so
abbreviations resolve as Tcl's do, and calling it reports
`chan X is not supported by this runtime`.

## Tcl 9.0.5

Of the channel fixes in Tcl 9.0.5, these reach a path the engines have:

- Input translation joins `\r` and `\n` only when they are one line ending.
- `close F write` on a channel with one open side names the side that is
  missing.
- A write past the file size limit reports `file too large` in Tcl 9.0.5, which
  ignores `SIGXFSZ`. The engines leave the signal alone, so the process ends, as
  it does with Tcl 8.6 and 9.1.0.

The socket, reflected channel, file event and `zipfs` fixes change commands the
engines do not have. The overread in `Tcl_ZlibInflate` is in Tcl's own C code;
the runtime's `zlib` passes slices to `flate2` and does not contain it.
