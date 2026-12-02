; Tcl-family highlights for Zed
;
; DO NOT EDIT — the command-classification `#any-of?` lists below are generated
; from `tcl-registry` (scoped to this language's dialect) by
; `cargo xtask gen-zed-queries`. Structural rules are a static template in that
; generator. Run `make generate` after registry changes.

; Comments
(comment) @comment

; Strings and escapes
(quoted_word) @string
(escaped_character) @string.escape

; Numbers
(number) @number

((simple_word) @number
  (#match? @number "^[+-]?[0-9]+$"))

((simple_word) @boolean
  (#any-of? @boolean "true" "false"))

; Variables
(variable_substitution) @variable

(set (id) @variable)

(argument
  name: (_) @variable.parameter)

; Tcl built-in variables from the shared special-variable catalogue
((simple_word) @variable.builtin
  (#any-of? @variable.builtin
    "argc" "argv" "argv0" "auto_execs" "auto_index" "auto_noexec"
    "auto_noload" "auto_path" "env" "errorCode" "errorInfo" "tclDefaultLibrary"
    "tcl_interactive" "tcl_libPath" "tcl_library" "tcl_nonwordchars" "tcl_patchLevel" "tcl_pkgPath"
    "tcl_platform" "tcl_precision" "tcl_prompt1" "tcl_prompt2" "tcl_rcFileName" "tcl_traceCompile"
    "tcl_traceExec" "tcl_version" "tcl_wordchars"))

; Procedure definitions
"proc" @keyword.function

(procedure
  name: (_) @function.definition)

; Control-flow keywords parsed as dedicated grammar nodes
["if" "else" "elseif"] @keyword.control
["while" "foreach"] @keyword.control
["catch" "try" "finally"] @keyword.control
["set" "namespace"] @keyword
"expr" @function.builtin

; --- generated from tcl-registry: control-flow commands ---
(command
  name: (simple_word) @keyword.control
  (#any-of? @keyword.control
    "case" "foreachLine" "lfilter" "lmap" "timerate"))

; --- generated from tcl-registry: language keywords ---
(command
  name: (simple_word) @keyword
  (#any-of? @keyword
    "apply" "break" "callback" "classvariable" "const" "continue"
    "coroutine" "error" "eval" "global" "interp" "link"
    "my" "mymethod" "next" "nextto" "oo::Helpers::callback" "oo::Helpers::classvariable"
    "oo::Helpers::link" "oo::Helpers::mymethod" "oo::Helpers::next" "oo::Helpers::nextto" "oo::Helpers::self" "oo::abstract"
    "oo::class" "oo::configurable" "oo::define" "oo::objdefine" "oo::object" "oo::singleton"
    "package" "rename" "return" "self" "source" "tailcall"
    "throw" "uplevel" "upvar" "variable" "yield" "yieldto"))

; --- generated from tcl-registry: built-in commands ---
(command
  name: (simple_word) @function.builtin
  (#any-of? @function.builtin
    "after" "append" "array" "auto_execok" "auto_import" "auto_load"
    "auto_load_index" "auto_mkindex" "auto_mkindex_old" "auto_qualify" "auto_reset" "binary"
    "cd" "chan" "clock" "close" "concat" "coroinject"
    "coroprobe" "debug" "dict" "disconnect" "divmod" "encoding"
    "eof" "exec" "exit" "exp_continue" "exp_internal" "exp_pid"
    "exp_version" "expect" "expect_after" "expect_background" "expect_before" "expect_tty"
    "expect_user" "fblocked" "fconfigure" "fcopy" "file" "fileevent"
    "flush" "fork" "format" "fpclassify" "frexp" "gets"
    "glob" "history" "incr" "info" "interact" "join"
    "lappend" "lassign" "ledit" "lindex" "linsert" "list"
    "llength" "load" "log_file" "log_user" "lpop" "lrange"
    "lremove" "lrepeat" "lreplace" "lreverse" "lsearch" "lseq"
    "lset" "lsort" "match_max" "modf" "oo::copy" "open"
    "overlay" "parity" "parray" "pid" "pkg::create" "pkg_compareExtension"
    "pkg_mkIndex" "puts" "pwd" "read" "readFile" "regexp"
    "regsub" "remove_nulls" "remquo" "safe::AddSubDirs" "safe::AliasEncoding" "safe::AliasEncodingSystem"
    "safe::AliasExeName" "safe::AliasFileSubcommand" "safe::AliasGlob" "safe::AliasLoad" "safe::AliasSource" "safe::AliasSubset"
    "safe::BadSubcommand" "safe::CheckFileName" "safe::CheckInterp" "safe::DeleteHookName" "safe::DetokPath" "safe::DirInAccessPath"
    "safe::Exists" "safe::FileInAccessPath" "safe::GetAccessPath" "safe::InterpCreate" "safe::InterpInit" "safe::InterpNested"
    "safe::InterpSetConfig" "safe::InterpStateName" "safe::InterpStatics" "safe::IsInterp" "safe::Lappend" "safe::Log"
    "safe::NestedOk" "safe::NestedOkName" "safe::PathListName" "safe::PathNumberName" "safe::PathToken" "safe::RejectExcessColons"
    "safe::Set" "safe::Setup" "safe::StaticsOk" "safe::StaticsOkName" "safe::Subset" "safe::SyncAccessPath"
    "safe::Toplevel" "safe::TranslatePath" "safe::Unset" "safe::VarName" "safe::VirtualPathListName" "safe::interpAddToAccessPath"
    "safe::interpConfigure" "safe::interpCreate" "safe::interpDelete" "safe::interpFindInAccessPath" "safe::interpInit" "safe::setLogCmd"
    "safe::setSyncMode" "scan" "seek" "send" "send_error" "send_log"
    "send_tty" "send_user" "sleep" "socket" "spawn" "split"
    "strace" "string" "stty" "subst" "system" "tclLdAout"
    "tclLog" "tclPkgSetup" "tclPkgUnknown" "tcl_endOfWord" "tcl_findLibrary" "tcl_startOfNextWord"
    "tcl_startOfPreviousWord" "tcl_wordBreakAfter" "tcl_wordBreakBefore" "tell" "time" "timer"
    "timestamp" "trace" "trap" "unicode" "unknown" "unload"
    "unset" "update" "vwait" "wait" "writeFile" "zipfs"
    "zlib"))

; Highlight unset / variable arguments as variables
(command
  name: (simple_word) @_kw
  arguments: (word_list) @variable
  (#any-of? @_kw "unset" "variable"))

; Generic command calls
(command
  name: (simple_word) @function)

; Operators recognised as dedicated tokens by the vendored tree-sitter-tcl
; grammar
(unpack) @operator

[
    "!" "!=" "%" "&" "&&" "*"
    "**" "+" "-" "/" "<" "<<"
    "<=" "==" ">" ">=" ">>" "^"
    "eq" "in" "ne" "ni" "|" "||"
    "~"
] @operator

; Word-shaped operators (TIP 461 string-ordering, iRules words) the vendored
; grammar parses as a plain word rather than a dedicated token — matched by
; content, like `@boolean` below.
((simple_word) @operator
  (#any-of? @operator
    "ge" "gt" "le" "lt"))

; Punctuation
["{" "}" "[" "]" ";"] @punctuation.bracket
