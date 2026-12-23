# tclsh parity vectors on `work`

Measured at `f1cae64ea9` with `python3 tools/parity.py <work tree> <run_script binary> 9.0,8.6` over `rust/tcl-vm/tests/data/tclsh_parity` (66 vectors, releases 8.6 and 9.0). `want` and `got` show the first differing line. A `timeout` is 10 s with no exit.

```
132 runs per engine
vm: 40 vectors differ in 76 runs
  array_ensemble 9.0 exit 1 | want [b'compiled-array-for {0 {k v}}'] | got [b''] | b'actual original array member key native handler policy is not selected\n'
  array_messages 8.6,9.0 exit timeout | want [b'bare 1 {wrong # args: should be "array subcommand ?arg ...?"} {TCL WRONGARGS}'] | got [b''] | b''
  array_search_lifecycle 8.6,9.0 exit timeout | want [b'array 1 {first second}'] | got [b''] | b''
  builtin_dict_ensemble 8.6,9.0 exit 0 | want [b'qualified 1 {wrong # args: should be "::tcl::dict::size dictionary"}'] | got [b'qualified 1 {wrong # args: should be "dict size dictionary"}'] | 
  character_command_offsets 8.6,9.0 exit timeout | want [b'0 0 {{0 0}} 0 Xbc'] | got [b''] | b''
  child_alias_tokens 8.6,9.0 exit timeout | want [b'issue-alias: 0 foo'] | got [b''] | b''
  child_background_events 8.6,9.0 exit timeout | want [b'before {}'] | got [b''] | b''
  child_package_preference 8.6,9.0 exit timeout | want [b'1.0 2.0a1 2.0a1 1.0'] | got [b''] | b''
  condition_errors 8.6,9.0 exit 0 | want [b'missing operand at _@_ | in expression "1 +_@_" |     (parsing expression "1 +") |     invoked from within  | got [b'missing operand at _@_ | in expression "1 +_@_" |     invoked from within | "expr {1 +}" |     ("uplevel" b | 
  dead_code_locals 8.6 exit 0 | want [b'CCCC--C-C-CCC'] | got [b'CCCCCCCCCCCCC'] | 
  dict_callback_usage 8.6,9.0 exit 0 | want [b'qualified 1 {wrong # args: should be "::tcl::dict::get dictionary ?key ...?"} {TCL WRONGARGS}'] | got [b'qualified 1 {wrong # args: should be "dict get dictionary ?key ...?"} {TCL WRONGARGS}'] | 
  dict_reconfigured_callbacks 8.6,9.0 exit 0 | want [b'mapped 1 {wrong # args: should be "::tcl::dict::get dictionary ?key ...?"} {TCL WRONGARGS}'] | got [b'mapped 1 {wrong # args: should be "dict get dictionary ?key ...?"} {TCL WRONGARGS}'] | 
  encoding_tables 8.6,9.0 exit 1 | want [b'ok e282acc5a0c3a9'] | got [b'error {unknown encoding "cp1252"} {TCL LOOKUP ENCODING cp1252}'] | b'.6} continue\n    flush stdout\n    fconfigure stdout -encoding ..."\n    (file "/home/user/work/rust/tcl-vm/tests/dat
  info_frame_evaluation_chain 8.6,9.0 exit 0 | want [b'4'] | got [b'legacy'] | 
  info_frame_forwarded_literals 8.6,9.0 exit 0 | want [b'eval source 18 1'] | got [b'eval legacy'] | 
  info_frame_lifecycle_methods 8.6,9.0 exit 1 | want [b'1 <constructor> ::C 0'] | got [b''] | b'be {frame} {\n            set method {}\n           ..."\n    (file "/home/user/work/rust/tcl-vm/tests/data/tclsh_pari
  info_frame_renamed_declarers 8.6,9.0 exit 1 | want [b'class ::D method m'] | got [b''] | b'be {frame} {\n            set result {}\n           ..."\n    (file "/home/user/work/rust/tcl-vm/tests/data/tclsh_pari
  info_frame_renamed_procedures 8.6,9.0 exit 0 | want [b'renamed ::q'] | got [b'legacy'] | 
  interp_cancel_compiled_catch 8.6,9.0 exit timeout | want [b'proc-literal 1 original NONE {0 0 0}'] | got [b''] | b''
  interp_cancel_compiled_phases 8.6,9.0 exit timeout | want [b'{} nested-error 1 original {0 0 0} 0'] | got [b''] | b''
  interp_cancel_completion 8.6,9.0 exit timeout | want [b'{} bare ok 1 canceled {TCL CANCEL ICANCEL canceled} 0 no'] | got [b''] | b''
  interp_cancel_idle_boundary 8.6,9.0 exit timeout | want [b'cancel 0 {}'] | got [b''] | b''
  interp_cancel_idle_result 8.6,9.0 exit timeout | want [b'{interp cancel c custom-message} => 0 {} - | 1 custom-message {TCL CANCEL ICANCEL custom-message}'] | got [b''] | b''
  interp_cancel_idle_unwind 8.6,9.0 exit timeout | want [b'1 1 {eval unwound}'] | got [b''] | b''
  interp_cancel_inline_stack 8.6,9.0 exit timeout | want [b'inline 1 original {0 0 0 0 0}'] | got [b''] | b''
  interp_cancel_unwind_options 8.6,9.0 exit timeout | want [b'1 canceled {TCL CANCEL IUNWIND canceled} 1 {1 1 0 0}'] | got [b''] | b''
  interp_lookup_error_codes 8.6,9.0 exit timeout | want [b'1 <could not find interpreter "a z"> <TCL LOOKUP INTERP {a z}>'] | got [b''] | b''
  kernel_grammars 8.6 exit timeout | want [b'0 <4294967295> <NONE>'] | got [b''] | b''
  linked_variable_cells 8.6,9.0 exit timeout | want [b'upvar-missing-child: 1 {can\'t access "rel::q": parent namespace doesn\'t exist}'] | got [b''] | b''
  loop_frames 8.6,9.0 exit 1 | want [b'p14: boom |     while executing | "error boom " |     (procedure "e" line 1) |     invoked from within | "e | got [b'p14: boom |     while executing | "error boom " |     (procedure "e" line 1) |     invoked from within | "e | b' x {1} {\n    while 1 {\n        if 1 {\n            e\n        }\n    }\n}"\n    (file "/home/user/work/rust/tcl-vm/t
  package_unknown_delivery 8.6,9.0 exit 0 | want [b'direct_and_load 0 2.0 2.0 yes'] | got [b'direct_and_load 0 2.0 2.0 no'] | 
  proc_wrong_args 8.6,9.0 exit timeout | want [b'1 <wrong # args: should be "::a::b x">'] | got [b''] | b''
  return_expr_errors 8.6,9.0 exit 0 | want [b'1 {invalid bareword "starts_with" | in expression "$uri starts_with "/api""; | should be "$starts_with" or  | got [b'1 {invalid bareword "starts_with" | in expression "$uri starts_with "/api""; | should be "$starts_with" or  | 
  stdin_chunks 8.6,9.0 exit timeout | want [b'a'] | got [b''] | b''
  string_surface 8.6 exit 0 | want [b'0 <abcdef> <NONE>'] | got [b'0 <> <NONE>'] | 
  switch_compile 8.6,9.0 exit timeout | want [b'--------------------'] | got [b''] | b''
  tcloo_unknown_filter 8.6,9.0 exit timeout | want [b'0 <unknown:-sync:get k>'] | got [b''] | b''
  traced_read_miss 8.6,9.0 exit 0 | want [b'elem-to-scalar: 1 {can\'t read "a(k)": no such element in array} {TCL READ VARNAME}'] | got [b'elem-to-scalar: 1 {can\'t read "a(k)": no such variable} {TCL READ VARNAME}'] | 
  unknown_command_codes 8.6,9.0 exit timeout | want [b'1 {invalid command name "nosuch"} {TCL LOOKUP COMMAND nosuch}'] | got [b''] | b''
  variable_error_codes 8.6,9.0 exit 0 | want [b'1 <can\'t unset "a(z)": no such element in array> <TCL LOOKUP ELEMENT z>'] | got [b'1 <can\'t unset "a(z)": no such element in array> <TCL UNSET VARNAME>'] | 
runtime: 38 vectors differ in 73 runs
  array_ensemble 8.6,9.0 exit 0 | want [b'qualified {::tcl::array::anymore ::tcl::array::default ::tcl::array::donesearch ::tcl::array::exists ::tcl: | got [b'qualified {::tcl::array::anymore ::tcl::array::default ::tcl::array::donesearch ::tcl::array::exists ::tcl: | 
  array_messages 8.6,9.0 exit 0 | want [b'unknown-alone 1 {unknown or ambiguous subcommand "bogus": must be anymore, default, donesearch, exists, for | got [b'unknown-alone 1 {unknown or ambiguous subcommand "bogus": must be anymore, default, donesearch, exists, for | 
  array_search_lifecycle 8.6,9.0 exit 1 | want [b'traces {{ordered {} array} {ordered {} array} {ordered {} array} {ordered {} array} {ordered {} array}}'] | got [b''] | b'ch, or unset\n    while executing\n"array statistics ordered"\n    (file "/home/user/work/rust/tcl-vm/tests/data/tclsh
  builtin_dict_ensemble 8.6,9.0 exit 0 | want [b'qualified 1 {wrong # args: should be "::tcl::dict::size dictionary"}'] | got [b'qualified 1 {wrong # args: should be "dict size dictionary"}'] | 
  character_command_offsets 8.6,9.0 exit 0 | want [b'invalid-start 1 {bad index "invalid": must be integer?[+-]integer? or end?[+-]integer?}'] | got [b'invalid-start 0 {0 {}}'] | 
  child_alias_tokens 8.6,9.0 exit 0 | want [b'child-delete-missing: 1 {alias "missing" not found}'] | got [b'child-delete-missing: 0 {}'] | 
  child_background_events 8.6,9.0 exit 2 | want [b'default {{root idle} {child default default_failure}}'] | got [b'default {{root idle}}'] | b'run_script: execution refused: host event-source inventory native handler policy is not selected\n'
  child_package_preference 8.6,9.0 exit 0 | want [b'1.0 2.0a1 2.0a1 1.0'] | got [b'1.0 1.0 1.0 1.0'] | 
  condition_errors 8.6,9.0 exit 0 | want [b'missing operand at _@_ | in expression "1 +_@_" |     (parsing expression "1 +") |     invoked from within  | got [b'missing operand at _@_ | in expression "1 +_@_" |     while executing | "expr {1 +}" |     ("uplevel" body  | 
  constant_fold_errors 8.6,9.0 exit 0 | want [b'cannot use non-numeric string "a" as left operand of "+" |     invoked from within | "while {"a" + 1} {} "  | got [b'cannot use non-numeric string "a" as left operand of "+" |     while executing | "while {"a" + 1} {} " |    | 
  dead_code_locals 8.6 exit 0 | want [b'CCCC--C-C-CCC'] | got [b'-------------'] | 
  dict_callback_usage 8.6,9.0 exit 0 | want [b'qualified 1 {wrong # args: should be "::tcl::dict::get dictionary ?key ...?"} {TCL WRONGARGS}'] | got [b'qualified 1 {wrong # args: should be "dict get dictionary ?key ...?"} {TCL WRONGARGS}'] | 
  dict_reconfigured_callbacks 8.6,9.0 exit 0 | want [b'original 1 from_callback 0'] | got [b'original 1 from_callback 1'] | 
  encoding_tables 8.6,9.0 exit 1 | want [b'ok e282acc5a0c3a9'] | got [b'error {unknown encoding "cp1252"} {TCL LOOKUP ENCODING cp1252}'] | b'.6} continue\n    flush stdout\n    fconfigure stdout -encoding ..."\n    (file "/home/user/work/rust/tcl-vm/tests/dat
  exec_child_failure 8.6,9.0 exit 0 | want [b'1 <child process exited abnormally> <CHILDSTATUS PID 1>'] | got [b'1 <"exec" is not supported under the WASM runtime> <NONE>'] | 
  info_frame_lifecycle_methods 8.6,9.0 exit 0 | want [b'1 <constructor> ::C 0'] | got [b'0 {} ::C 0'] | 
  info_frame_renamed_declarers 8.6,9.0 exit 0 | want [b'class ::D method m'] | got [b'class ::C method m'] | 
  info_frame_renamed_procedures 8.6,9.0 exit 0 | want [b'renamed ::q'] | got [b'renamed ::p'] | 
  interp_cancel_compiled_catch 8.6,9.0 exit 2 | want [b'proc-literal 1 original NONE {0 0 0}'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_cancel_compiled_phases 8.6,9.0 exit 2 | want [b'{} nested-error 1 original {0 0 0} 0'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_cancel_completion 8.6,9.0 exit 2 | want [b'{} bare ok 1 canceled {TCL CANCEL ICANCEL canceled} 0 no'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_cancel_idle_boundary 8.6,9.0 exit 2 | want [b'cancel 0 {}'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_cancel_idle_result 8.6,9.0 exit 2 | want [b'{interp cancel c custom-message} => 0 {} - | 1 custom-message {TCL CANCEL ICANCEL custom-message}'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_cancel_idle_unwind 8.6,9.0 exit 2 | want [b'1 1 {eval unwound}'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_cancel_inline_stack 8.6,9.0 exit 2 | want [b'inline 1 original {0 0 0 0 0}'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_cancel_unwind_options 8.6,9.0 exit 2 | want [b'1 canceled {TCL CANCEL IUNWIND canceled} 1 {1 1 0 0}'] | got [b''] | b'run_script: execution refused: native interpreter worker native handler policy is not selected\n'
  interp_lookup_error_codes 8.6,9.0 exit 0 | want [b'1 <could not find interpreter "z"> <TCL LOOKUP INTERP z>'] | got [b'1 <could not find interpreter "z"> <NONE>'] | 
  kernel_grammars 8.6 exit 0 | want [b'0 <86400> <NONE>'] | got [b'1 <invalid command name "::tcl::clock::add"> <TCL LOOKUP COMMAND ::tcl::clock::add>'] | 
  linked_variable_cells 8.6,9.0 exit 2 | want [b'elem-which: 0 {}'] | got [b'elem-which: 0 ::x::a'] | b'run_script: execution refused: original variable lookup diagnostic native handler policy is not selected\n'
  loop_frames 8.6,9.0 exit 1 | want [b'p13: boom |     while executing | "error boom " |     (procedure "e" line 1) |     invoked from within | "e | got [b'p13: boom |     while executing | "error boom " |     (procedure "e" line 1) |     invoked from within | "e | b' x {1} {\n    while 1 {\n        if 1 {\n            e\n        }\n    }\n}"\n    (file "/home/user/work/rust/tcl-vm/t
  package_unknown_delivery 8.6,9.0 exit 0 | want [b'exact 0 2.0 2.0 no'] | got [b"exact 1 {can't find package exact 2.0} 2.0 no"] | 
  parse_error_frames 8.6,9.0 exit 0 | want [b'extra-quote-more: 1 {extra characters after close-quote} | extra characters after close-quote |     while e | got [b'extra-quote-more: 1 {extra characters after close-quote} | extra characters after close-quote |     invoked | 
  return_expr_errors 8.6,9.0 exit 0 | want [b'1 {invalid bareword "starts_with" | in expression "$uri starts_with "/api""; | should be "$starts_with" or  | got [b'1 {invalid bareword "starts_with" | in expression "$uri starts_with "/api""; | should be "$starts_with" or  | 
  string_surface 8.6 exit 0 | want [b'0 <abcdef> <NONE>'] | got [b'0 <> <NONE>'] | 
  switch_compile 8.6,9.0 exit 0 | want [b'z |     while executing | "error z" |     ("a" arm line 1) |     invoked from within | "switch a a {error z | got [b'z |     while executing | "error z" |     ("a" arm line 1) |     invoked from within | "switch a a {error z | 
  tcloo_unknown_filter 8.6,9.0 exit 1 | want [b'1 <wrong # args: should be "d m">'] | got [b'1 <wrong # args: should be "my unknown m">'] | b' {\n        method unknown {m args} { return "unknown:$m:$a..."\n    (file "/home/user/work/rust/tcl-vm/tests/data/tcl
  traced_read_miss 8.6,9.0 exit 0 | want [b'elem-to-scalar: 1 {can\'t read "a(k)": no such element in array} {TCL READ VARNAME}'] | got [b'elem-to-scalar: 1 {can\'t read "a(k)": no such variable} {TCL READ VARNAME}'] | 
  variable_error_codes 8.6,9.0 exit 0 | want [b'1 <can\'t read "nosuch": no such variable> <TCL LOOKUP VARNAME nosuch>'] | got [b'1 <can\'t read "nosuch": no such variable> <TCL READ VARNAME>'] |
```
