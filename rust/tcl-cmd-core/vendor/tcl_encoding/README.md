# Vendored Tcl encoding tables

These are **unmodified** tables from C Tcl's `library/encoding/` directory, for
`encoding convertfrom`, `encoding convertto`, `encoding names`, `source -encoding`,
`fconfigure -encoding` and `exec -encoding` in both Rust runtimes. In
`tcl_cmd_core::encoding`:

| Letter | Encodings | Read by |
| --- | --- | --- |
| `S` | single-byte | `table`, at compile time |
| `D`, `M` | two-byte, and one or two bytes | `multibyte`, on first use |
| `E` | escape sequences that switch between other tables | `escape`, on first use |

Tables change between releases. For example, 9.0 leaves cp1252's five unassigned
bytes undefined where 8.x reads each as the character of the same value. Each
release era therefore reads its own copy:

| Directory | Source tree | Also read by |
| --- | --- | --- |
| `8.4.20/` | Tcl 8.4.20 | 8.5.19 (byte-identical tables) |
| `8.6.18/` | Tcl 8.6.18 | |
| `9.0.5/` | Tcl 9.0.5 | 9.1.0 (byte-identical tables) |

A directory holds a table only where its entries differ from the previous era's.
`../../src/encoding/table_index.rs` names the file each era reads.

`ascii` and `iso8859-1` are not vendored, because the runtimes implement them
directly.

## Updating

With the pinned source trees under `tmp/` (the `fetch-tcl-source` skill), run:

```bash
python3 scripts/codegen/vendor_tcl_encodings.py
```

This rewrites this directory and the index. Pass `--check` to report drift
without writing. The script fails if two releases of one era stop shipping
identical tables, apart from trailing blanks.

## Licence

Tcl is distributed under the BSD-style Tcl licence; see
[`license.terms`](license.terms). These files are copyright their original
authors (the Tcl Core Team and contributors) and are redistributed unmodified
under that licence.
