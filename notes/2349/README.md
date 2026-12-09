Owner: group 2 agent.

## 2026-12-08 fix (worktree /home/user/wt-2349, branch claude/regexp-store-error-2349, stacked on #2342's branch)

- probe.tcl; c-<rel>.txt pinned tclsh; vm-before.txt / runtime-before.txt (fresh binaries) differ;
  vm-after.txt: all five releases match.
- Release fact `TclVersion::regex_store_error_names_variable` (8.4, 8.5: C stores with flags 0 and
  writes `couldn't set variable "NAME"`, no errorCode; 8.6+ keep the store's error with
  TCL_LEAVE_ERR_MSG) + `CmdError::regex_variable_store` (tcl-cmd-core).
- VM cmd_regexp.rs `regex_store_error` for regexp and regsub stores; 8.6+ codes come from #2342.
- Runtime cmd_regex.rs `store_error`: regexp now routes through `var_error` (was "couldn't set match
  variable" on every release), 8.4/8.5 wrap for both; a confined store keeps its refusal
  (engine_cases.rs confinement test no longer special-cases regexp).
- Regressions: tcl-vm parity vector regex_store_errors (runtime.skip: runtime sets no 8.6+ codes),
  runtime/rust/tests/regex_store_release.rs (messages, all five releases). red.log / runtime-red.log
  fail before, green.log / runtime-green.log pass after.
