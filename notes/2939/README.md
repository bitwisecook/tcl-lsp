# #2939 C shim string-rep NULs

S10 routes the C shim's stored NUL encoding and decoding through `tcl-syntax::utf`, the same byte codec as the WASM runtime. The shim adds the trailing C-string NUL after encoding the value. The new owner test failed to import the borrowed-input restoration entry point in the existing module. After the change, all five standalone UTF tests passed.

## Native Tcl oracle

[The extension](repros/storednul.c) reports the bytes and length returned by `Tcl_GetStringFromObj` for [four controls](repros/storednul.tcl). Compile it against each reference Tcl's own headers and stubs library. For each pinned release, `release` is its major.minor version, `include` is its `generic` source directory, and `stubs` is the corresponding built stubs library. Run in the `repros` directory.

```sh
cc -shared -fPIC -Wall -Wextra -Werror -I"$include" storednul.c "$stubs" \
  -o "storednul-$release.so"
"tclsh$release" storednul.tcl "$release"
```

Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all print the same bytes. Empty text has length zero and an interior NUL has the stored spelling `c080`.

```text
empty {}
ascii 616263
interior 61c08062
multiple c080c3a9c080c080
```

The shim's encoding and decoding functions also passed all four matching Rust representation controls in a standalone harness, plus a damaged-byte control preceding a stored NUL. This ran alongside all five UTF owner tests. The full C shim crate suite still needs to run.
