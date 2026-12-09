# #2163 — group 9 (2026-12-09)

The remaining 8.5 case (`format` of values just past the 64-bit range) was checked with the
#2485 build (`claude/group9-2485` 61fe98390d on rust c15ee09e0a + #2483).
Witness `c2163.tcl` runs `%d %ld %lld %x %u` over 9223372036854775807, 9223372036854775808,
18446744073709551615, 18446744073709551616, -9223372036854775808 and -9223372036854775809.
tclsh 8.5.19 prints `format %d 9223372036854775808` as `-8`. Fresh tclvm and runtime/rust
`run_script` are SAME as tclsh 8.4.20 / 8.5.19 / 8.6.18 / 9.0.5 / 9.1.0 (stdout, stderr, exit).
The narrow-ABI (ILP32/LLP64) and WASM widths stay as #2463 left them: LP64 modelled on all hosts.
