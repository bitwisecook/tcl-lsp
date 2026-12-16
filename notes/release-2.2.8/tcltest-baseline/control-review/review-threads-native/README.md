# #3066 native Tcltest review matrix

The five review cases and their controls produced 48 passing tests and two expected skips. Tcl 8.4.20 cannot run the two `dict update` tests. Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0 passed all ten tests. [Full matrix](run/results.tsv) · [Fixture expectations and SHA-256 hashes](fixtures.tsv)

| Review case | Positive witness | Control | Versions verified |
| --- | --- | --- | --- |
| `dict update` | Present key binds `value` and returns `1`. | Absent key leaves `value` unset, and its read errors. | 8.5.19–9.1.0 |
| Computed array write | `set a($key) 1` with `key=k` binds `a(k)` and its later read returns `1`. | Reading `a(k)` before the write errors. | All five pins |
| Unbraced `if` | `if 1` runs `set found 1`, and the next read returns `1`. | `if 0` skips the absent read. The following `return ok` produces Tcl completion `return` with result `ok`. | All five pins |
| Global `upvar` | Linking to an existing `::known` returns `1`. | Linking to an unset `::known` leaves the later `linked` read undefined. | All five pins |
| `while` exit | The body sets `found`; the condition then exits, and the later read returns `1`. | The reachable `break` exits before the write, and the later `found` read errors. | All five pins |

Each script starts with `package require tcltest` and uses a qualified `::tcltest::test` with an explicit expected completion and result. The negative tests pass when Tcl reports the expected missing-variable error. Each Tcltest driver itself exited zero. The replay verifies the reported patchlevel and expected `dict` availability independently. The ten fixture scripts are in `fixtures/`, and each invocation's command, stdout, stderr and exit status are under `run/<patchlevel>/`.

```bash
receipt_dir=/tmp/chunk02-3066-native.aQBuzo
export TCL_LSP_TCL_BIN_DIR=/workspace/tcl-lsp-chunk02-native/tmp/native-bin
output_dir=$(mktemp -d)
python3 "$receipt_dir/replay.py" --output-dir "$output_dir"
cmp "$receipt_dir/run/results.tsv" "$output_dir/results.tsv"
```

The SHA-verified CLI built at `19a036f` was probed with `--require-fresh --show-suppressed --code W210 --dialect tcl8.6`. It emits the reference diagnostic on all four genuine missing-read controls and emits six false W210 warnings. The false warnings are on the present dictionary key, computed array write, both unbraced conditions, existing global alias and post-loop read after a guaranteed write. [Fresh red probe](product-red-19a036f.json)
