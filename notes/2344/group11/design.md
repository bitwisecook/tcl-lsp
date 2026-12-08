# #2344: the runtime's C-visible NUL should be `C0 80`

Checkout: `/home/user/tcl-lsp` @ 79857da2 (read-only). Paths are repo-relative. RT = `runtime/rust/src`.

## Summary

**Recommendation: B′.** The stored `bytes`/`length` fields always hold C's modified UTF-8. obj.rs is the one boundary:
- Internal producers encode `00`→`C0 80` when they attach a string rep.
- Internal readers decode `C0 80`→`00` when they copy the rep out.
- `Tcl_NewStringObj` from C stays verbatim, as C's `TclInitStringRep` is.

Everything above obj.rs keeps today's raw-`00`/UTF-8 invariant, so the script level does not change. C sees C's bytes. `Tcl_GetString` still returns `objPtr->bytes` unchanged, so there is no lifetime problem. This is the cshim's model (`rust/tcl-cshim/src/obj.rs:144-175` `encode_text`/`decode_bytes`; `ffi.rs:126-138` `c_text`; `ffi.rs:222-227` `Tcl_NewStringObj` verbatim).

---

## 1. Inventory

### C reference (checked in the source and with real tclsh)
- **`Tcl_NewStringObj` keeps a raw `00` raw.** `Tcl_NewStringObj` calls `TclNewStringObj`, which calls `TclInitStringRep`, which is a plain `memcpy` (tcl9.0.5 `tclStringObj.c:245-258`, `tclInt.h:4529-4537,4921-4929`). `Tcl_GetString` later returns the raw `00`.
- **U+0000 is written as `C0 80` in every release.** In 9.0.5 `Tcl_UniCharToUtf` (`tclUtf.c:227-235`), `(unsigned)(ch-1) < UNICODE_SELF-1` leaves 0 out of the one-byte path. 8.4.20 `tclUtf.c:165-172` does the same with `ch > 0`. So 8.4–9.1 need no release gating.
- **Both spellings read as NUL.** `Tcl_UtfToUniChar` reads a raw `00` as U+0000 (`tclUtf.c:459-470`) and `C0 80` as U+0000. `TclpUtfNcmp2` special-cases `C0 80` (`tclUtf.c:1504-1521`).
- **But byte-level paths keep them apart:**
  - `string equal` on two pure strings uses `memcmp` (`tclStringObj.c:3790`), so a raw `00` and `C0 80` compare unequal.
  - `Tcl_GetRange`'s fast path copies bytes, so a raw `00` survives `string range` (`tclStringObj.c:773-781`).
- **tclsh probe across 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0** (script `/tmp/claude-0/s/453848410557/scratchpad/nulprobe.tcl`):
  - `string length a\0b` = 3.
  - `string bytelength` = 4 in 8.4–8.6 (absent in 9).
  - `encoding convertto utf-8` gives `610062`.
  - `llength "a\0b c"` = 2.
  - `binary format c 0` gives `00`.

  The runtime already matches all of these.

### Where the runtime produces a NUL (all raw `00` today)
- **Parser backslash** `\0`/`\x00`/`\u0000`: RT/parse.rs:565 → `rust/tcl-syntax/src/backslash.rs:75` `decode_value_bytes` → `text.rs:217` `push_codepoint`, which uses `char::encode_utf8` and so gives `00`.
- **Other backslash decoding:** RT/subst.rs:164, dict.rs:398, cmd_switch.rs:324.
- **`format %c 0`:** cmd_format.rs:23.
- **`encoding convertfrom`:** cmd_misc.rs:246.
- **Byte-array string shimmer** (`binary format`/`decode`, zlib): bytearray.rs:80-89.
- **tcl-cmd-core string results** (`string repeat`/`map`/`range`/`index`/`reverse`/`trim`, `split`, …): value_ops.rs:113-123 and 325-337.
- **List/dict rendering:** list.rs:133, dict.rs:252.
- **Channel input:** cmd_chan.rs:428 (`read`), 487 (`gets`).
- **Results:** interp.rs:6512 and 6587.
- **Codegen literals:** codegen_abi.rs:504-523 and 1545.

All of these funnel into obj.rs:
- `new_string_bytes` :502
- `interp::new_string` interp.rs:11694. It calls `new_string_obj` :479, the same function `Tcl_NewStringObj` uses.
- `set_string_rep` :320
- `string_append_inplace` :554

These four all end in `set_owned_string` :398.

### Where the runtime reads string bytes
- **Read choke points:**
  - `obj::bytes_of` obj.rs:379 (44 callers)
  - `interp::obj_bytes` interp.rs:11731 (640 callers)
  - `vars::resolve_var_bytes` vars.rs:1053-1075
  - The only other `get_string` callers are tests (vars.rs:1249, bignum.rs:1346, lib.rs:218-272).
- **Direct field reads:**
  - budget.rs:272 (`length`, for the value-size budget)
  - cmd_info.rs:71 (`representation`)
  - obj.rs's own capacity bookkeeping
- **Text consumers that would break on `C0 80`** (they matter only for design A):
  - **Script parse** (parse.rs:202-209): non-UTF-8 input goes to `scalar_projection_preserving_offsets` (tcl-syntax text.rs:74), which returns `None` on `C0`. A script holding a NUL then **parses to zero commands**.
  - **`split_list`** (parse.rs:740-743): `is_text` fails, so it returns `ListError::NotUtf8`.
  - **dict parse** (dict.rs:390): returns `DictError::NotUtf8`.
  - **`bytes_to_str`/`as_text`** (value_ops.rs:59-70, 126-131): falls back to Latin-1, so `string length a\0b` would be 4.
  - **`decode_bytes_in`** (backslash.rs:63-66): returns non-UTF-8 input undecoded, so subst/switch/dict skip escapes.
  - **`encode_output_bytes`** (tcl-cmd-core channel.rs:1024-1037): a utf-8 channel writes `C0 80` raw; other encodings go Latin-1.
  - **`binary_bytes`** (bytearray.rs:113-120): would hand `C0 80` to `binary scan`/`convertto`.
  - **env** (env_trace.rs `host_text`): relies on the raw `00`.
  - **number reads** (typed_value.rs:186,352).
  - **Totals:** 272 `from_utf8` sites in RT, 86 in tcl-cmd-core, 26 in tcl-syntax.
- **C API readers:**
  - capi.rs:450 (index key), 634, 656, 818.
  - `Tcl_NumUtfChars`/`Tcl_UtfNcmp` (capi.rs:726-761) go through `tcl_syntax::utf`, which already reads `C0 80` as one NUL (utf.rs:56-58). `pkga_eq` stays correct either way.
- **Out-of-crate reader:** `rust/tcl-engine-wasm/src/session.rs:724` `read_string`. session.rs:419 and host_call.rs:112-119 use it to read every result, error code and host-command argument through the exported `Tcl_GetStringFromObj`.

## 2. Designs

**(A) Canonical `C0 80`, decoded at each consumer.** Every producer above must encode, and every text consumer must decode. That means the 272+86+26 `from_utf8` sites and their fallbacks, which currently fail silently (empty parse, `NotUtf8`, Latin-1). It also needs edits in tcl-syntax and tcl-cmd-core (`channel.rs`, `string.rs`, `list.rs`, `TclText::is_text`, `backslash`), which are other groups' crates. Commit ffe8f533ce did exactly this across 21 files and 6 crates. It depended on `RawString`/`NativeStringProtocol`, which this branch does not have (`git merge-base --is-ancestor` says it is not an ancestor, and there is no `raw_string.rs`/`native_string.rs`). A missed site regresses the script level silently, which is very risky.

**(B) Convert at capi.rs.** A separate C-facing buffer (a side table) breaks `Tcl_GetString(o) == o->bytes`. Rewriting the rep in place on `Tcl_GetString*` keeps the pointer rule, but has two problems:
1. Extensions that read `objv[i]->bytes`/`length` directly without calling `Tcl_GetString` first see the raw `00`. tcl.h:155-158 documents `bytes` as readable.
2. After the rewrite, the runtime's own readers see `C0 80` in that object. So the read-side decode is needed anyway.

Pure B is therefore B′ without the store-side encode, plus a hole for direct reads.

**(B′) The stored form is C's; obj.rs translates (recommended).**
- **Blast radius:** obj.rs, two functions in interp.rs, one in vars.rs. No consumer changes, because the internal view is byte-identical to today's.
- **Correctness:** C-visible bytes are C's for every path, including direct `->bytes`/`->length` reads, list/dict/bytearray/int reps, and in-place appends. `length` is C's length (`C0 80` counts 2).
- **Lifetime:** unchanged. The rep is already in C form when the extension asks.
- **Inbound:** a counted raw `00` from `Tcl_NewStringObj` stays raw in `bytes`, so `Tcl_GetString` returns it byte for byte, as C does. Internally it reads as NUL, as `Tcl_UtfToUniChar` does.
- **Performance:** one `memchr` per store (`contains(&0)`) and one per internal read (`contains(&0xC0)`). `0xC0` never occurs in valid UTF-8. The read path already allocates and copies, and decoding happens in place on that copy.
- **Accepted residuals.** Both need an extension to pass a counted raw `00`, which C itself treats as non-canonical:
  - `string equal` of a raw-`00` value against a `C0 80` value says equal (C says unequal).
  - `string range`/list rendering of a raw-`00` value re-spells the NUL as `C0 80` (C keeps it raw).

## 3. Implementation plan (B′)

**obj.rs**
1. Add two helpers:
   - `store_form(&[u8]) -> Cow<[u8]>`: `00` → `C0 80`; borrows when the input has no NUL.
   - `decode_stored_in_place(&mut Vec<u8>)`: `C0 80` → `00`, compacting in place; a no-op unless the bytes contain `0xC0`.
2. Route the internal store paths through `store_form`:
   - `new_string_bytes` (:502): encode, then call `set_owned_string`.
   - `set_string_rep` (:320): encode.
   - `string_append_inplace` (:554): encode `piece`, then use the encoded length for growth. Pieces from C (`TclHost_AppendResultString`) contain no `00`, so for them this is a no-op.
3. Keep verbatim: `new_string_obj` (:479, the `Tcl_NewStringObj` path), `duplicate`, the int/double update procs, `new_obj`.
4. Make `bytes_of` (:379) decode. Leave `get_string` (:671) as the verbatim C accessor, and document that.

**Other runtime files**
5. interp.rs:11694: make `new_string` call `obj::new_string_bytes` instead of `new_string_obj`. interp.rs:11731: make `obj_bytes` delegate to `obj::bytes_of`, so there is one decode site.
6. vars.rs:1066-1074: use `obj::bytes_of`.
7. Optional, for exactness: capi.rs:450 should compare the C-form key (`get_string`) with the C table, as C does.

**Docs**
8. Update obj.rs and capi.rs module docs, `include/tcl.h:155-158` (NUL is `C0 80`), and `docs/design/runtime/c-extension-abi.md` §4.2 (:146) plus the divergence note at :357-362.

**Shared helper.** It genuinely belongs in `tcl_syntax::utf`. The owner row (`docs/design/contracts/shared-utility-contracts-rust.md:44,294-304`) already owns "`C0 80` is a NUL", and three consumers re-derive it: the runtime, `tcl-engine-wasm`, and the cshim's `encode_text`/`decode_bytes`. If cross-crate edits must stay out of this PR, keep the two helpers private in obj.rs and file the move.

**Mandatory companion outside `runtime/rust`.** The `tcl-engine-wasm` host reads every result through `Tcl_GetStringFromObj`. Without a decode in `session.rs:724` `read_string`, NUL results under wasmtime become U+FFFD. Its `tests/under_wasm.rs:58-61` `DIVERGENCES` rows must also move back into the agreeing cases. Coordinate with that crate's owner in the same PR.

**Tests**
- **Failing first, through the product surface:** in `runtime/rust/tests/pkga_extension.rs:47-62`, empty `DIVERGENCES` and update its doc. `every_vector_answers_what_c_tcl_answers` then fails today with `"a+c"` vs `"a\0b+c"` and `"x"` vs `"x\0y"`, and passes after the fix. `the_vectors_leave_nothing_allocated` already covers the leak counters. (The `run` helper needs no change, because `result_bytes` decodes.)
- **New `capi_surface.rs` test**, built from its `run`/`register` helpers:
  - (a) After `set v a\u0000b`, `Tcl_GetStringFromObj(Tcl_GetObjResult)` gives `61 C0 80 62` with length 4, and `strlen` is 4.
  - (b) The same "no `00` before `length`, has `C0 80`" check for `[list a\u0000b c]`, `[binary format c 0]`, `[format %c 0]`, `[string repeat \u0000 2]`, `[encoding convertfrom utf-8 [binary format c 0]]`, and `append v \u0000` done in place.
  - (c) `Tcl_NewStringObj("a\xC0\x80b",4)` stored in a variable: `string length` 3, `string equal` against `a\u0000b` is 1, `encoding convertto utf-8` gives `610062`.
  - (d) `Tcl_NewStringObj("a\0b",3)`: `Tcl_GetStringFromObj` returns `61 00 62` with length 3 (verbatim), and `string length` is 3.
  - (e) `tcl_test_finalize() == 0`.
- **obj.rs unit tests** for the helpers: round trip; a lone trailing `C0`; `C0 C0 80`; an empty input.
- **Script-level parity guard** (behaviour should not change): the probe rows above per release, via `run_script_builtin_surface.rs` or `rust/tcl-vm/tests/data/tclsh_parity/string_surface.tcl`. The latter is shared data, so check with its owner first.

## 4. Risks
- **WASM (`wasm32-wasip1`):** no new dependencies; `<[u8]>::contains` is in core. Side modules read `bytes` at offset 4 and now see `C0 80`. The host needs the decode described above. The codegen ABI never reads the field directly; `tcl_codegen_puts` goes through `puts_cmd` → `obj_bytes`.
- **Release axis:** the stored form does not depend on the release (all of 8.4–9.1 use `C0 80`). Script-level release differences read decoded text or byte arrays, so they are untouched:
  - `bytelength` counts NUL as 2 via `TclText::tcl_byte_width` (tcl-cmd-core string.rs:54-64).
  - 9.x strict `convertfrom` rejects `C0 80` (encoding.rs:409).

  The runtime emulates no Jim release, so the prior art's Jim axis does not apply. Separately and out of scope: 8.x C stores non-BMP characters as surrogate pairs. That is another C-visible difference, and this same choke point is where it would be handled.
- **Leak counters:** the encode and decode buffers are temporary `Vec`s and are not counted. `set_owned_string` still makes exactly one `buf_alloced`, and the in-place append still reallocs. `counters::finalize` is unaffected; the pkga leak test runs the NUL rows.
- **Hot paths:** `obj_bytes` (640 callers), `new_string`, list/dict rendering and `append` each gain one `memchr`. If anyone is worried, measure it under wasmtime with an `experiments/string_rep.rs`-style microbenchmark, as the porting method asks.
- **Behaviour shifts:** `budget::measured_bytes` now counts a NUL as 2, which is C's length. `representation` shows C-form bytes, as C does.
