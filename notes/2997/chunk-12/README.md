# #2997 and #2129 encoding replay

Fresh TclVM and standalone builds at `32922c361806df1cb37cd803d4726a3040ca3a06` ran against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. The [126 transcripts](2997-baseline.jsonl) cover the [archived channel and encoding fixtures](../../2330/group11), the [surrogate source fixture](surrogate-source.tcl) and [ordinary script decoding](script-encoding.tcl). Runs used `LC_ALL=C.UTF-8`, with additional `LC_ALL=C` script decoding controls. The input file `u.txt` contains UTF-8 `café`. The surrogate child file contains ASCII `set text {`, the bytes `ed a0 80`, and ASCII `}` plus a newline.

- C206 the physical output of cp1252, EBCDIC, ASCII and ISO-8859-1 channels matches the pinned shells in all 14 product runs. This fixture uses `-profile tcl8` on Tcl 9 and reads the files outside Tcl. The old Tcl readback still differs. [Physical bytes](2997-output-bytes.jsonl) [Fixture](channel-output-bytes.tcl)
- C183 input still differs in both products. Reading UTF-8 `café` as ISO-8859-1 gives `636166c383c2a9` in C Tcl and `636166c3a9` in the products. The roundtrip also exposes binary and cp1252 channel read differences.
- C205 both products still reject cp1252, ISO-8859-2 and KOI8-R as the system encoding. C207 both omit `identity` on Tcl 8.4–8.6 and refuse its conversion. The Tcl 9 absence control agrees.
- C94 TclVM replaces Tcl 8.5/8.6's isolated source surrogate with U+FFFD. Standalone does the same on 8.5 and preserves it on 8.6. The Tcl 9 rejection controls match.
- #2129 in the C locale Tcl 8.4–8.6 read the UTF-8 literal `é` as two ISO-8859-1 characters, while both products read one character. Tcl 9 and the UTF-8-locale controls agree. The earlier optimiser soundness fix does not address the remaining front-end source encoding declaration and decode provenance.

Full upstream `encoding.test` and `utfext.test` runs for C28 remain. Keep channel reads, source ingress and the registry's encoding catalogue on their existing shared owners. [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2997#issuecomment-7774860436)
