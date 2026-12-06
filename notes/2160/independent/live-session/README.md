# Native #2160 LiveSession probe

This is temporary and lives outside the repository. synthetic.scf is
the 2-block reconstructed input from ../bare-stages.tcl. The original
report did not supply the exact SCF bytes. The harness asserts only the
block count, SNAT pool members, and virtual-server SNAT properties.

probe.rs calls the public LiveSession::new API with the matching
framework directory. LiveSession::embedded is the same API with a
materialised framework. The stock CLI framework approximation cannot
configure the Rust iRules compiler or register the native pure functions.
The native probe checks and reports all three settings as
profile=f5-irules surface=tcl8.4 release=8.4 before loading the SCF
loader. The implementation uses the iRules 8.4.6-era grammar and a plain
8.4 builtin surface, then registers native pure functions and runs
orch::init during construction. No test-only profile override is used.

The probe uses ::tmm::_orig_source to load scf_loader.tcl after the
framework installs its source wrapper. It records start and finish on
host stderr around bootstrap, source, fixture binding, the reporter's
_extract_blocks call, load_string, and both query calls. Host stderr
markers are independent of LiveSession's captured guest stdout, which
is drained only after each eval returns. The expected stdout is:

    blocks 2
    members /Common/10.0.5.1 /Common/10.0.5.2
    fields snat /Common/sp_out

## After the serial gate

Run from the checkout that supplied the compiler revision being
investigated. Use that checkout's isolated build environment and the same
Rust toolchain and profile as the existing gate. Capture exact Cargo
artifact JSON rather than picking rlibs by glob or modification time.

    probe_dir=/tmp/tcl-since-225/2160/independent/live-session
    git rev-parse HEAD > "$probe_dir/probe-revision"
    # Add the gate's explicit --profile or other build choices if applicable.
    cargo build --locked -p tcl-irule-test --message-format=json > "$probe_dir/build.jsonl"
    python3 "$probe_dir/link-native.py" "$probe_dir/build.jsonl"
    python3 "$probe_dir/run-serial.py" "$probe_dir/probe" "$PWD/rust/tcl-irule-test/tcl"         --timeout 105 | tee "$probe_dir/native-run.jsonl"

The linker helper rejects missing or ambiguous rlibs. It assumes the
native host target and the same toolchain as the supplying build. The
runner executes stock 8.4 and 8.5 bare and with the Tcl framework, then
the real native session. It records elapsed wall time, child CPU, stage
markers, output, and exit status under a per-process limit. Use a fresh
process per revision and keep serial. Preserve separate logs for a
before and after compiler revision. A timeout after extract start and
before extract done isolates the hot stage without treating bootstrap
or SCF source compilation as extraction. A load timeout after a
completed extraction implicates the public loader path instead.

The four stock controls were run with two-second caps and all produced
the expected stdout. The native harness was formatted and its API use
reviewed, but has not been linked or run. No Cargo commands ran during
this preparation.
