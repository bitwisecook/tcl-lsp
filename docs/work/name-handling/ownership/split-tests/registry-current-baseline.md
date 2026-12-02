# Registry 264 baseline after P5

The registry suites ran at `1a58f52134a8f423977118bceaaac966036147d0` with `CARGO_INCREMENTAL=0` and `TCL_REGISTRY_TEST_INSTALL=1` and empty. The two settings produced identical test IDs and results. P1 removed the process-wide fallback. The registry library still uses its temporary in-tree surfaces during unit tests, and the installed integration harnesses use the catalogue explicitly. Passing in both modes therefore records a baseline for the current fixture.

| Harness | Passed per mode | Failed per mode |
|---|---:|---:|
| `tcl-registry --lib` | 1,954 | 8 |
| `tcl-registry --doc` | 6 | 0 |
| `tcl-registry-it --tests --no-fail-fast` | 375 | 9 |
| `tcl-catalogue --tests` | 7 | 0 |
| `tcl-registry --test package_protocol_oracle` | 3 | 0 |
| **Total** | **2,345** | **17** |

Every run used `scripts/dev/failset.py run` with `-- --test-threads=1`, a fresh failset entry for each setting and `failset.py compare`. The package differential tests used pinned Tcl 8.4–9.1 and required Jim. The [named baseline](registry-current-baseline.tsv) links the 2,362 observed current IDs to all 2,358 historical inventory IDs through exact names or recorded P4/P5 test splits. Two current tests were added since the original census. Their homes, installation requirements and category appear in the named baseline.

## Failure observations

- **String trim.** The Rust fold declines `string trim "\x00hi\x00" "\x00"`. All five pinned C Tcl releases and Jim returned `hi` for this call. The test exposes a possible missed fold.
- **Binary format.** Tcl 8.4.20 rejects `binary format iu 42` with `bad field specifier "u"`, while the Rust route returns `2a000000`. Tcl 8.5.19 through 9.1.0 and Jim accept it and return those bytes. The failing test stops at the first Tcl 8.4 mismatch, which suggests a release-specific guard is missing.
- **Operator visibility.** One it_3 test expects bare `!`, and one it_5 test expects bare `+` in Tcl 9.0. Tcl reports no bare `!` in any pinned release and lists `::tcl::mathop::!` in 8.5 and later. Preserve the distinction between bare and namespaced lookup when reviewing the two expectations.
- **iRules descriptors.** The installed HTTP header value descriptor admits one or two arguments. The one-argument expectation predates the two-argument setter documented on the row. Another assertion expects HTTP header insert to report a read effect. A separate profile test assumes a registered `bgerror` spec. The run establishes the assertion mismatches, and the setter row cites BIG-IP evidence.
- **Source case selection and pattern typing.** Three source-case tests expect unknown selection where the query reports otherwise. Two glob tests expect generic `Glob` where the authored Tcl row returns `FilesystemGlob`. Keep the option-terminator, exact operand and uncertain-layout controls when reconciling the expectations.
- **Remaining descriptor checks.** The clause-role check reports that loop assigns an undeclared Body role. The abbreviation sweep reports no minimal prefix for Tcl 8.6 `oo::class create`. Three tcltest tests fail at the `testalarm`, `testaccessproc`, and `testchannel` presence checks. Their failure causes remain open.

The baseline does not transfer passing results to proposals that narrow the install or relocate public fixtures. Those cases still need replay in the extraction's harness.
