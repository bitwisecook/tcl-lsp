# v2.2.8

A stable patch almost entirely about correctness. `tcl opt`, `tcl minify`,
`tcl format`, the quick fixes and the refactorings were each compared with
tclsh 8.4 to 9.1 on many thousands of generated programs, and many ways in
which they could change a program are fixed. A rename now checks the files that
belong together and is refused, with the reason, where it finds a use that it
can't change. Tcltest files are analysed like other code, the formatter can keep
or repair hand-aligned columns, and both runtimes are faster and closer to C
Tcl, also on Windows.

## New features

- **TclOO**: new warnings for a `next` with nothing to call (W159) and for
  creating a class or object whose name is taken (W160), and for introspection
  or a class definition that names no class or object (W161). W128 covers a
  method called on a destroyed object, and wrong argument counts of class
  methods, `callback` and `link` are reported. (#3752) W315 also covers
  repeated or circular superclasses and names that can't be variables or
  filters, and W001 covers wrong `info class` and `info object` subcommands.
  Methods have signature help, and their hover shows the signature and comment.
  Completion offers the object's methods also after `[C new]` and for objects of
  classes in other files. Bodies of `oo::objdefine` and shortened or qualified
  definition words are highlighted and folded.
- **Tcltest files**: the scripts of a test are analysed, optimised and checked
  for tainted data like other code, with the constraints, imports and variables
  of the tests before them. Tests, constraints and custom match modes can be
  found and renamed, and `tcl test` runs them.
- **Aligned columns in the formatter**: set `tclLsp.formatting.alignment` to
  `preserve` or `align` to keep or repair hand-aligned columns, or mark a part of
  a file with `# tcl-lsp: format-begin alignment=align`. It is off by default.
  (#3742)
- **Formatting options in a comment**: `# tcl-lsp: format indentSize=2` at the
  top sets any option for the file, and `# tcl-lsp: format-begin
  booleanForm=preserve` to `# tcl-lsp: format-end` for a block. W162 reports an
  option or value that doesn't exist. In the editors, `.tcl-lsp.ini` now takes
  them all; eleven, such as `expand_abbreviations` and `docstring_style`, had no
  effect there. `tcl format` doesn't read that file: use a comment or
  `--option NAME=VALUE`, such as `--option alignment=align`. (#3742)
- **W234** reports `!`, `not`, `-`, `+` or `~` before a string that can't be a
  number, such as `! [HTTP::uri] contains "/admin"`, which raises an error at run
  time, and shows where the parentheses belong. (#3010, #3830)
- **Test panel** for tcltest files in VS Code and JetBrains, and a **BIG-IP
  Profiler** panel in VS Code.
- **Container images** for x86-64 and arm64 on ghcr.io:
  `ghcr.io/bitwisecook/tcl-lsp-cli:2.2.8` has only `tcl`, and
  `ghcr.io/bitwisecook/tcl-lsp-dev:2.2.8` a shell, Tcl 8.6 and 9.0, Tcllib and
  the three programs. (#2723)
- **Nix**: the repository is a flake for x86-64 and arm64 Linux and arm64 macOS;
  only x86-64 Linux has been built so far. `nix profile add
  github:bitwisecook/tcl-lsp` builds `tcl`, `tcl-lsp-server` and `tcl-mcp` from
  source, and `vscode-extension` is the VS Code extension for NixOS and Home
  Manager. (#3203)
- `interp cancel`, `array startsearch` and its companions, background error
  handlers, `timerate`, `foreachLine`, `readFile`, `writeFile` and ten more
  `file` subcommands in the bytecode VM, and `classmethod` and `initialise` of
  Tcl 9.0's TclOO in both runtimes.
- **The bytecode VM on Windows** reads drive letters and backslashes, searches
  files and starts programs as C Tcl does. (#3701) Scripts can read standard
  input with `gets`, `read`, `eof`, `seek` and `tell`. (#3808)
- **`clock`** in both runtimes follows Tcl 9.0.5 and 9.1.0, with free-form dates,
  half-hour and POSIX zones, and `-locale` for the 126 languages that Tcl ships.
  Free-form dates are read as each of Tcl 8.4 to 8.6 does, and `clock` also works
  on systems without `tzdata`. `%Z` in `clock format` follows Tcl's own zone
  files, for example `+0800` where 2.2.7 printed `+08`; a Tcl that uses the
  system's zone files still prints `+08`. (#2744, #2749, #3797, #3798)

## Moved to their own repositories

The BIG-IP tools that don't need the language server now have their own
repositories and releases. BIG-IP configuration, iRules and iApps work in the
editors, `tcl` and the MCP server as before. (#3090)

- **`f5-query`** comes from [f5-cli](https://github.com/bitwisecook/f5-cli), and
  tcl-lsp releases no longer contain `f5-query-*` files. `install.sh` still
  offers `f5`: it downloads the newest f5-cli release and checks it against that
  release's signed checksums. `TCL_LSP_F5Q_VERSION` picks another one. A script
  that downloads `f5-query` from a tcl-lsp release needs the new address.
- **The BIG-IP report generator** and its Python package are in
  [bigip-report](https://github.com/bitwisecook/bigip-report).
- **The iRule test framework** is in
  [bigip-irule-testing](https://github.com/bitwisecook/bigip-irule-testing). The
  MCP server still writes its tests; set `IRULE_TEST_LIB` to the `tcl` directory
  of that repository to run them.
- **The iRules-to-XC translator** is developed in
  [f5-xc-rs](https://github.com/bitwisecook/f5-xc-rs). The editors still offer
  it.

## Improvements

- **Rename** follows a name through quoted scripts, command prefixes,
  `upvar`, `global`, `namespace export`, ensembles, TclOO and files joined by
  `source` or `package require`, also in files that aren't open. It sees files
  that are loaded by a loop, `glob`, a loader procedure or `pkgIndex.tcl`, and
  leaves a separate script with the same name alone. (#3755) The editor stays
  usable while a long rename is being checked, and repeated renames in large
  projects can take half the time or less. (#3845)
- **Formatter**: a comment after `;` at the end of a line stays on that line.
  Formatting a file twice gives the same text: a line longer than the limit
  loses the extra blanks between its words before it is split, so some split
  lines look different once. "Generate docstring" follows the docstring
  settings.
- **Speed**: `tcl diag` is two or more times faster on files with hundreds of
  procedures, and no longer slows down sharply on deeply nested `[catch {…}]`.
  (#3773) Loading a file of 4,000 procedures into the bytecode VM takes less
  than a second instead of most of a minute, and 40,000 procedures take 1.6 GB
  of memory instead of 30 GB. (#2978) It compiles a procedure when it is first
  called. (#3625) `lappend`, `dict set` and `append` there, and `lset` in both
  runtimes, no longer copy the whole value, and a list that a command has read
  as a string isn't parsed again. (#3803, #3823)
  In a folder with hundreds of files, such as all of Tcllib, hover and
  completion answer within a second or two while you type, instead of half a
  minute, and requests stay fast while many open files are read again, for
  example after a spec pack changes. (#2546) Several slow requests at once, such
  as an outline or a hover in a large file, no longer hold up every other request.
  (#3859)
- **Tcl 8.6 now means 8.6.19**: both runtimes follow its changes to `clock` (dates
  before the year 1, time zone rules), traces on aliased array elements,
  execution traces, `upvar`, `exec`, `regexp` and `env`, and its Unicode 18
  character tables. (#3839)
- The bytecode VM loads the packages of the library that `TCL_LIBRARY` names,
  so `package require tcltest` and Tcl's own test files run in it.
- 169 argument counts of Tcllib commands follow the real procedures.
- The BIG-IP features are built on the published `bigip-*` crates and their
  traffic maps, and read past a lone `"` in an iRule.
- The Vivado dialect knows `set_property -dict`.
- Every program, package and container image now carries the licence texts of
  what it bundles: the parts of Tcl and Tcllib, the Rust crates and the web
  packages. `tcl licences`, `tcl-mcp --licences` and `tcl-lsp-server --licences`
  print them. (#3802, #3822)
- The VS Code extension and the compiler explorer draw their diagrams with a
  smaller build of Mermaid, without the ELK layout engine. If you ask
  `/diagram` for a mindmap, an architecture diagram or a formula, it is no
  longer drawn. (#3831)

## Bug fixes

- **Optimiser and minifier rewrites that changed a program**: values and stores
  that are read or written through `upvar`, `uplevel`, `eval`, `apply`, traces,
  callbacks, renamed commands, computed names, array indexes, nested commands
  or another iRule event; precedence, quoting and number spelling in
  expressions; loops, `switch` and `try`; recursion turned into a loop; and
  names that `minify --compact` and `--aggressive` shortened in one place only.
  An assignment stays in front of a `switch` without `--` whose string may be an
  option. (#3744) A variable that `{*}{set b 1}` uses keeps its name. (#3801)
  `tcl opt`, `tcl minify` and the quick fix leave a command as it is when releases
  of Tcl 8.6 or 9.0 give different values for it. (#3839)
- **Replaced commands**: `tcl opt` and `tcl minify` no longer treat a command
  such as `if` as Tcl's own when the program replaces it in a branch or an arm of
  `switch`, through a procedure that runs by `uplevel`, `apply`, `after`, a
  trace, `coroutine`, `subst` or a variable, or under a computed name such as
  `rename $name old_$name` whose value the program shows. The name and the
  definition are also followed through variables, lists, arrays and scripts that
  the program builds, such as `uplevel #0 [list proc $name $args $body]`. That also
  holds in very long and deeply nested programs. (#3592, #3794, #3795, #3818,
  #3826)
- **Formatter**: quotation marks after `{*}`, blanks after a backslash, long
  strings and conditions, and Format Selection inside a command keep the
  program. `enforceBracedExpr` no longer braces a word that may hold an operator
  or a whole expression; a lone `$c` or `[…]` stays unbraced. (#3722) A stray
  quotation mark after a word's closing quote, as in `"a"b"`, stays where it is.
  (#3835, by `willowquant`)
- **Rename** is refused for more of the rare forms that silently changed a
  program, such as calls through an ensemble or object held in a variable,
  methods that Tcl calls on a channel handler, subcommands of an ensemble whose
  procedure was renamed, and a procedure such as `cmd_work` that the program
  calls as `cmd_$c`. (#3745, #3834, #3844) So is a variable that the program reads
  with `subst $$x` or `expr $$x`, or whose name from `info vars` it joins with other
  text. A full copy of the code in the project, as in Tcllib's `build` folders, no
  longer stops a rename. (#3845) Renaming a method no longer changes
  `export`, `filter` and similar words of a method with the same name on the
  other side of the class, and follows `self export` and `self forward … my` into
  the classes that a class makes. It is refused when a class made by a class of
  classes still uses the old name where the rename can't change it: in its own
  methods, through `next`, in a class made with `new`, or in another file. (#3787,
  #3828, #3865) A closed file that another
  program changes is read again first. (#3763, #3846)
- **Navigation**: find references and go to definition stay on the right place
  while you type, and work on `deletemethod`, on `renamemethod` in another file
  and on class methods beside an `oo::define`. (#3764, #3767) Closing a diff view
  no longer puts its text into the workspace for a moment. (#3759)
- **JetBrains**: "Generate Mermaid Diagram" writes text that Mermaid accepts, and
  the labels keep quotation marks and brackets. (#3832)
- **VS Code**: the BIG-IP Profiler panel ignores messages that don't come from
  the extension.
- **Quick fixes and refactorings**: fixes for unbraced code and expressions,
  `eval`, typographic quotes, `catch` and `# noqa` no longer break the script,
  and "Extract", "Inline", "Convert to switch" and "De Morgan" keep its result
  or are refused with a reason. (#3772)
- **False warnings**:
  - W210 around `catch`, `upvar` helpers, `switch`, Tcllib procedures that set a
    variable, computed names, scripts built by `list` and `linsert`, and a
    script that reads a variable of the procedure it is passed to; on a name that
    another file's command sets in `while {[command]}`, or that is always set
    together with the one that `info exists` tests; and on the parameters of a
    procedure, method or lambda that is defined in a script passed to another
    command. (#3743, #3746, #3783, #3800, #3814, #3820, #3855) W214 counts a read by
    such a script as a use of the parameter.
  - W123 and W308 for commands and classes made by a factory, for a built-in
    command that `namespace path` makes available, for a package's command in
    the package's own namespace when another file requires the package, and for a
    method that another file, a computed command, an alias of `oo::define` or a
    procedure that is given the class adds. W123 on `test` without an import no
    longer depends on an installed Tcl. (#3749, #3754, #3789, #3825, #3836, #3854)
  - W123 on a class that is created under a computed name, such as
    `oo::class create $k`, when the file shows the value of the name. (#3866)
  - W123 and E003 in a definition through an alias, rename or import of
    `oo::define` or `oo::objdefine`, which is now read like the original. (#3856)
  - E002 and E003 after `rename`, with `{*}`, across unrelated files, and for a
    call of a namespace's own `close` that another file defines. (#3788, #3821)
  - In a file with an unclosed brace, the warnings no longer change with every
    edit. (#3847, by `willowquant`)
  - T100 to T102 on a socket's name, on a value that a test has shown to be a
    number, on files from tcltest's `makeFile`, and on a variable that a
    `checkbutton`, `radiobutton` or `scale` is linked to with `-variable`, because
    nobody types text there; on a global in which a procedure that returns input
    only stores a constant, through `uplevel`, `time`, a loop or a computed name;
    and T102 on text after a `regexp` pattern that every caller starts with
    something other than `-`. A tainted array element is reported once, and one in a
    command in a condition is judged by itself. (#3688, #3740, #3771, #3780, #3824,
    #3852)
  - W100, W120, W127, W138, W140 and W230.
- **Missed warnings**:
  - W210 for reads of an unset variable near nested scripts, after `dict with`
    and `dict update` on a known dictionary, after a loop whose first pass can
    `break`, before an `upvar`, `global` or `variable` link, after the linked
    variable or a write trace unset it, after `if {[catch {open $f; set x 1}]}
    {…}` whose error branch goes on, and in a script passed to a procedure that
    runs it in its own frame. Loops over a short literal list are followed pass by
    pass, and so are the error code that a `trap` names and an `unset` in
    `dict with`, `uplevel #0` or `namespace eval`. (#2551, #3093, #3126, #3673,
    #3677, #3801, #3819)
  - Tainted data passed by name, through arrays, through `regexp`, `regsub` and
    `scan`, into scripts inside other commands' words, in variables, in loops and
    in other interpreters, through a trace on a linked variable, also one that
    `interp alias` sets, and from text that a user types into a Tk widget, also
    one that a binding passes with `%W`, or a key binding. Input that another
    procedure reads into a shared interpreter is followed. Input used inside
    `catch` or `time` gives the same T100 to T105 as outside it, also in a condition
    or a `return`; checks of numbers such as `catch {expr {wide($n)}}` stay silent.
    (#3689, #3747, #3812, #3824, #3841)
  - W140 for `interp eval` of a deleted child in `switch`, `finally` and a
    substituted `catch` (#3608), an invalid direction such as `close $f
    sideways`, and dead stores in files with computed procedure names.
- **Hangs and crashes**: completion after `\;` or a `;` in a brace, a file
  closed during a request, letters such as é beside a name, an unmatched brace,
  a no-break space after an unclosed `[`, a body followed directly by a `[…]`
  with a non-ASCII character (#3842), many large files opened at once (#3827),
  and two programs on which `tcl diag` never ended. The bytecode VM no longer
  dies on an argument that isn't valid UTF-8 (#3809) or on a write past the
  process's file size limit (#3806).
- **Runtimes**: a script that changed the list or dictionary it was walking
  made the standalone runtime use freed memory; v2.2.7 has this fault too.
  `break`, `continue`, `return` and `yield` in nested scripts, error messages
  and codes, 8.4 number rules, encodings, `binary format`, `regexp` escapes,
  `clock` with the 8.5 library and links to array elements follow each
  release. `\W`, `\D` and `\S` no longer match a newline with `-line` or
  `-linestop`, and `[[:upper:]]` and `[[:lower:]]` with `-nocase` match digits too,
  as in Tcl; `tcl opt` no longer writes the wrong results into programs. (#3839)
  So do:
  - the lines that `info frame` and `errorInfo` give, among others after a
    backslash-newline, in a lambda, `try`, `switch`, `after` and `eval`, and the
    `errorInfo` of loops, `try` and `subst`. (#3008, #3659, #3786, #3796, #3804,
    #3829)
  - `vwait`, which returns after any write of its variable, read and write traces
    of `lset`, `ledit`, `lpop` and `append`, and the value of `interp set`; a
    trace no longer slows down other variables. (#2752, #3778, #3779, #3833)
  - the order of timers, and `timer` of Tcl 9.1 as an ensemble. (#2754)
  - `-translation crlf`, `flush` on a channel that isn't open for writing, and
    the error codes of `zlib` in the WebAssembly runtime. (#2750)
  - `subst` with a syntax error, and a backslash-newline in a braced word.
    (#3750, #3785)
  - `clock` used through `::tcl::clock::format` or by sourcing Tcl's own
    `clock.tcl`, and its zone files and settings. (#3769, #3799, #3805)
  - `file normalize` with symbolic links, `pwd`, `cd ~` and
    `tcl_platform(osVersion)` on Linux, and the attributes and types of macOS in
    `file attributes` and `glob`. (#3807, #3811)

## Known issues

- `f5-query` from f5-cli, which `install.sh` downloads, can't `fetch` or `push`
  over iControl REST; the one in tcl-lsp 2.2.7 could. Fetch with
  `--transport ssh` instead; `pull` still works over REST.
  ([f5-cli#12](https://github.com/bitwisecook/f5-cli/issues/12))
- `tcl opt` and `tcl minify` can still miss a command that a program replaces in
  a hidden way, such as under a name that it reads from a file. (#3826)
- In a very large file, such as Tcllib's `practcl.tcl`, a hover waits until you
  stop typing and some seconds more, as in 2.2.7. (#3850)
- In a folder with hundreds of files, a rename usually takes a few seconds and
  can take up to two minutes. It is refused when its check would take longer.
  (#3845)
- A rename is still refused for some safe names when the check can't prove them
  safe, for example a word that also stands in a text while the program computes
  names. The message names the line. Opening a smaller folder can help. (#3845)
- A rename can still miss a name that a program puts together in another file that
  it loads under a computed name, or anywhere if the parts first go into a
  variable or through `format`, `join` or `list`.
- A rename within about a second of a branch switch can leave out files that were
  just created. Wait a moment, then rename. (#3849)
- The runtimes don't have sockets, file events, `fcopy` and non-blocking channels
  (#3790), `chan create`, `chan push` and `chan pipe` (#3791) or `zipfs` (#3792).
  `zlib` is missing in the bytecode VM and incomplete in the WebAssembly runtime.
  (#3793)
- `tcl opt` can take up to twice as long as 2.2.7 on large files. (#3851)
- Analysis of very deeply nested scripts is still slow. (#2950)
- W308 is no longer given for an unknown method when a helper or a loop changes
  the class.
- Tcltest files can show more taint warnings (T100 to T104), because the bodies
  of the tests are analysed now, and a single T100 to T102 can still be false.
- Outside input isn't followed from a Tk widget used directly inside an
  expression (#3812), or from one that a binding passes on through `after` (#3824).
- W210 doesn't report reads after a `switch` or a loop whose body is built by a
  command, nor some after `continue`, `break` or `catch` in a loop with a long body
  or over a literal list of more than eight values. (#3819)
- W210 now covers the bodies of tcltest tests too, by the same rule as for a
  procedure: a variable that is set only under an `if` is reported.

# v2.2.7

A stable patch with new tooling for reporting and for BIG-IP, and another
large round of correctness work. `tcl report` and **Tcl: Generate Issue
Report** capture everything needed to reproduce a problem, the workspace index
can persist across restarts, and regular expressions get structured
diagnostics. TclOO analysis is much more complete, Tcl 9.1 bytecode and
runtime behaviour now follow the 9.1 release, and dozens of false positives and
optimiser rewrites are fixed, each checked against tclsh.

## New features

- **Issue reports**: `tcl report [FILE[:LINE:COL]]` and **Tcl: Generate Issue
  Report** (VS Code desktop and web, and the other editors through the shared
  LSP command) build one Markdown report with the build, dialect selection,
  effective settings with credentials and home paths redacted, the load tree,
  the index and the server's output. `--minimize CODE` reduces a reproducer
  and `--replay` rebuilds a workspace from a report bundle.
- **Persistent workspace index** (opt-in): workspace and library facts survive
  language server restarts, are revalidated against disk on start, and are
  shared per library installation across projects. Index status, clearing and
  workspace rebuild are exposed in every supported editor.
- **Regular expression diagnostics** from the parsed pattern and its effective
  flags: malformed patterns, suspicious repetition, network-shaped mistakes,
  invalid replacement captures and equivalent iRules operators, with SARIF
  output, saved baselines and CI controls.
- **BIG-IP CycloneDX VEX**: assess CVE applicability from release,
  provisioning and configuration evidence, export CycloneDX 1.6 VEX, and edit
  device-scoped statements in the generated report.
- **Tcltest**: harness commands that only the `tcltest` executable preloads are
  recognised per release, and diagnostics predicting the error an
  expected-error test checks for are shown as hints.
- Tcl 9.1: bytecode is laid out in 9.1's four-byte operand forms, and the
  runtimes gain the positive `subst` options, `interp set`, `lfilter`, Unicode
  normalisation and grapheme operations and the multi-result math functions.
  The Tcl 9.0 reference is now 9.0.5.
- `package forget`, `package files` and `package prefer` in the standalone
  runtime, with each release's option table.

## Improvements

- **TclOO**: references, rename, definition and completion follow classes and
  members through qualified names, `oo::define`, `oo::objdefine`, `my`,
  `self`, callbacks, forwards, filters, mixins and constructor substitutions,
  across files. Arity and W308 respect inheritance and visibility, and the VM
  dispatches unknown methods and filters, and names `new` objects, as TclOO
  does.
- Diagnostics follow statically resolvable computed `source` paths in the CLI
  and the language server.
- Workspace indexing does far less repeated work: 25–40% faster on large
  projects.
- Completion works inside procedure bodies, control bodies, array indices and
  nested substitutions, including iRules event subcommands.
- Packs shipped by an installed `tcl pkg` dependency are discovered.
- MCP and Spec Studio default to Tcl 8.6, and VS Code's settings defaults now
  match the server's, so a file behaves the same in VS Code and the CLI.
- String, list, regexp and integer operations use each release's character
  units, bounds and number parsing, in the analyser, the optimiser and both
  runtimes.
- Error codes, `errorLine` and parse-error messages match C Tcl.
- Every source file carries the AGPL header, and CI checks it.
- Dependencies refreshed for current advisories (serde, serde_json, ecdsa,
  p521, setuptools, DOMPurify) and Wasmtime re-pinned at 51.0.0.

## Bug fixes

- **False-positive diagnostics**: W210 and W213 across frames, `upvar`,
  `uplevel 0`, TclOO methods, existence guards and caller-frame writes; W105
  for Tk's additive `+script`; W140, W230, W232 and W240–W242 bounds and loop
  reads; T100 taint for pipe-free `open` and receiver classes; E100/E102 for a
  literal `]` or `}` in an argument; W127 for configurable classes; arity and
  option diagnostics across releases; and W214 anchored at line 1 for a
  procedure created by a factory.
- **Optimiser rewrites that changed a program's output**: folds through
  rebound builtins, ensembles and command substitutions that leave their
  script, stores observable through traces, `upvar` callees and unseen code,
  loop rotations, procedure binding before O103, O115 under computed command
  words, O122 self-call counting, and string subcommands a release lacks.
- Extract variable never overwrites an existing variable, and rename refuses a
  name an ensemble's export glob no longer admits.
- Minify keeps Tcl 8.4 variable names and literal dollars intact, and removing
  a store takes its whole line.
- Code lenses are no longer duplicated or shown at a substituted class name.
- The bytecode VM matches tclsh for `exec` child failures, interpreter paths,
  `incr` on an absent cell, NUL inside values, single-byte encodings and
  `INT64_MIN` on 8.4 and 8.5.
- Open documents are re-routed when a pack reload changes the set, and a
  Tk compile is stamped with the Tk environment.

# v2.2.6

A stable patch built around correctness. The optimiser stops producing
programs that behave differently from the ones it was given, a long run of
reported false-positive diagnostics is gone, and the bytecode VM and the WASM
runtime now match tclsh 8.4–9.1 on errors, numbers, paths and encodings.
Jim Tcl is selectable everywhere a dialect is, VS Code can keep Git and review
views out of workspace analysis, and the JetBrains plugin supports 2026.3.

## New features

- **Jim Tcl** is a first-class dialect: selectable in the VS Code picker, in
  workspace and project settings, by its language ID, a file directive or a
  `jimsh` shebang, and on the command line as `--dialect jim`.
- Every dialect list — CLI help, MCP, editor manifests and settings schemas,
  the Compiler Explorer and Spec Studio — now comes from one environment
  registry, so pack-declared environments and aliases work everywhere.
- VS Code: documents opened through view-only schemes (Git revisions, review
  tools) are kept out of workspace analysis, so an old revision's procedures no
  longer resolve, or hide arity errors in, the working tree. The scheme list is
  configurable.
- Tcl 9.1: `switch -integer` (TIP 730), the regex `\z` anchor, and
  `::tcl::unsupported::grapheme`; the 9.1 reference is now the 9.1.0 release.
- `tcl::unsupported::representation` in both the VM and the WASM runtime.
- `clock format`, `scan` and `add` honour `-timezone` with Tcl's rules (named
  zones, fixed offsets, POSIX TZ strings, `:localtime`), print `%Z`, and do
  day and weekday arithmetic in local wall-clock time across DST.
- iRules: a `string map` that escapes `& < > " '` to character references
  earns `HTML_ESCAPED`, so the standard HTML escape no longer draws IRULE3001.

## Improvements

- One diagnostic policy sits below the language server, CLI, MCP and code
  actions, including configuration precedence and an explanation for each
  suppressed finding.
- The optimiser honours the editor's profile, master switch, per-code settings
  and suppression directives when it applies a whole document, not only when
  it offers individual rewrites.
- `catch` bodies inside procedures are compiled and optimised like the rest of
  the procedure, and the expression rewrites that apply to `set v [expr …]`
  now apply to `return [expr …]`.
- SpecTcl pack roles and highlighting survive indexing and refresh, and a
  custom pack applies to the files and folders it is configured for.
- `tcl opt` optimises each file as its own program and reports only edits that
  change the source; `tcl highlight` keeps tabs verbatim in plain and HTML
  output.
- The first workspace query respects the configured scan budget.
- JetBrains: verified against IntelliJ IDEA 2026.2 and 2026.3 and CLion 2026.2
  alongside the 2025.3 floor, with fewer deprecated platform API uses.
- Toolchain and dependencies: Rust 1.99.1, Node.js 26, TypeScript 7, Wasmtime
  51, and every Rust, npm, Gradle and Python lockfile refreshed for current
  security advisories. Direct uses of the unmaintained `chrono` crate are gone.

## Bug fixes

- **False-positive diagnostics**: W210 for variables bound by `lassign`,
  `dict with`, Tcltest setup/body/cleanup scripts and other script words; W212
  for dynamic variable names; S100/S101/S102 for numbers read from lists or
  initialised with `-Inf`; T100 for boolean values and `$argc`; W114 for nested
  `expr` in a quoted expression; W301 for multiline `list`; W103 for the result
  of `[file normalize]`; W110 where `eq` would change the answer; W220 for
  stores read through `upvar`, computed array indices and nested expressions;
  E002 for `socket -server`; E204 positioning; and spurious W121.
- **Optimiser rewrites that changed a program's output**, each checked against
  tclsh: folds through a shadowed or renamed builtin, braced and quoted words
  in `return` and `expr`, stores read by conditions, callbacks, `regexp`,
  `scan` and `binary scan` match variables, `try … finally` on every exit,
  assignments whose value can raise, constant propagation that dropped
  whitespace, loop-to-recursion conversion, empty loop bodies, and nested
  closing braces when unwrapping an `if`.
- A workspace procedure no longer overrides a spec pack's keyword
  classification, so tokens stop flipping between keyword and function.
- Semantic tokens are no longer off by one for a nested command substitution in
  command position inside an expression.
- References and Code Lens count methods called through `my` in inherited
  TclOO classes.
- SpecTcl command arity diagnostics reach the language server, not only the
  CLI.
- `{}` is read as an empty list.
- VS Code rename keeps file operations when a view-only document is involved.
- The bytecode VM and the WASM runtime match tclsh 8.4–9.1 on: errorInfo and
  error codes across nested substitutions, `return -code`, `tailcall` and
  stray `break`/`continue`; 8.4's running-bytecode model; integer and double
  parsing and printing, `format` widths and Tcl 9 `I` modifiers; release-
  specific index grammar; `file` handling of a leading `//` and `~`;
  `encoding convertfrom`/`convertto`; `::env` tracking the host environment;
  package version validation and loader errors; `yield` through `uplevel N`
  and inside package loading; safe child interpreters; TclOO private
  variables; `{*}` command heads; and per-release regex error wording.
- iRules: sanitiser and command rows that BIG-IP 21.1 does not implement are
  removed, so the taint checks no longer accept them.

# v2.2.5

A stable patch with a broad correctness sweep. The bytecode VM and the WASM
runtime gained a long run of TclOO and command-lifecycle fixes, the refactor
engine now reads variables and command boundaries the way the segmenter does,
and `# noqa` is finally honoured the same way everywhere. The language server
also stops outliving the editor that started it.

## New features

- iRule translation to F5 Distributed Cloud renders pasteable **XC Console
  documents**, derives DNS-1035-safe object names, and ships the accompanying
  docs set.
- The BIG-IP object-graph, embedded-rule, minimiser and partition-rename
  commands, and `tcl-lsp.xcTranslate`, are dispatched by the language server,
  so every editor gets them rather than only the ones with bespoke wiring.
- The workspace scan's file budget is a setting, so a large monorepo can raise
  it instead of silently indexing a truncated workspace.
- The registry answers which substitutions a call performs, and the Spec Studio
  forms expose the resolver.
- IRULE5001 honours the debug gate its message has always promised, and stays
  off bodies that always run.

## Improvements

- `# noqa` is honoured by `diag`, `lint` and `validate` through one shared
  helper; `disable=*` works on an abstaining document; and a quick-fix is no
  longer offered for a check a `noqa` already silences. A marker must be a real
  `# noqa`, not the bare word appearing in prose.
- The CLI reports the source-text findings the editor publishes, so the two
  surfaces agree.
- SpecTcl corpus analysis batches synthetic calls, parallelises independent
  overlays and shares analyser and optimiser compilation units; SslicTcl
  consolidates its certificate metadata probes.
- Comment and documentation prose across the tree now states what the code does
  and why, rather than how it came to be, with UK spelling throughout —
  including the W307 diagnostic text and the Spec Studio callback-taint help.

## Bug fixes

- The language server exits within a bounded grace once its session is over and
  runs its exit watchdog on an OS thread, instead of leaving a `tcl-lsp-server`
  process behind after the editor closes.
- It no longer waits for the workspace index while holding the document map,
  and refreshes every locked workspace when a dependency changes.
- A spec-pack directory outside the workspace is watched by base URI rather than
  an absolute glob. The old pattern was matched against the workspace instead,
  which made eglot watch every directory in the project until it ran out of file
  descriptors and failed to start.
- Generating a deeply nested dict's string representation no longer recurses
  once per level, so a dict built through `{*}` argument expansion cannot
  overflow the native stack.
- A long sweep of TclOO and command-lifecycle correctness in the bytecode VM and
  the runtime: identity preserved across namespace generations and command
  moves, retirement phased and qualified by generation, deferred tailcall
  activations installed, command generations re-resolved after callbacks, stable
  variable cell identity, `dict info`, `array get` element read traces, hidden
  command execution traced, byte-valued script completions preserved, and the
  error stack retained across an explicit `info`.
- The refactor engine classifies extract-proc variables at the frame boundary
  and over the whole statement tree, keeps the reads a substituting command
  makes, reads a braced word as the literal it is, resolves inline-variable uses
  inside command substitutions, takes extract-variable boundaries from the
  segmenter, and guards inline-proc against a body's nested statements.
- The optimiser stops O107 emptying complexity-guarded bodies, scopes
  runtime-selected frame opacity to its own frame, and walks lowered `eval` and
  `uplevel` bodies for binding effects.
- `subst`'s switches are read only through the registry, and the binary field
  grammar has a single owner gated per release.
- `f5-query` names the rustls crypto provider per `ClientConfig` rather than
  relying on a process-wide default.
- The Sublime plugin is held to its 3.8 host in the formatter as well as the
  plugin, and the TMM shim patchlevel is restored.
- The GitHub Pages deploy builds again: a helper left ungated after the x509
  caveats were removed was dead code in the report-WASM build, which denies
  warnings.
- W218's padding is repaired.

# v2.2.4

This stable patch is mostly the JetBrains plugin. Three defects made it
largely unusable — Tcl files opened as plain black text, the Compiler
Explorer never opened at all, and the settings page could neither scroll nor
fit its own contents — and all three are fixed. The explorer's linear views
also gained real editor tabs, and the plugin now tells the truth about which
language-server features a JetBrains IDE actually asks for.

## Breaking changes

- The JetBrains plugin now requires **IntelliJ 2025.3 or newer**. Semantic
  highlighting is the reason: it is the only language-server capability the
  platform makes opt-in, and taking that opt-in requires building against
  2024.3 at minimum, while moving off the getters deprecated since 2025.2
  requires 2025.3. Users on 2024.1 through 2025.2 keep the version they have
  and stop receiving updates.

## New features

- Compiler Explorer views open in ordinary editor tabs. **Open in editor**
  puts the current view in a read-only tab where find, folding and the colour
  scheme all work, and moving the caret through it reveals the matching source
  span. The CFG, WASM and optimiser-diff panes stay in the tool window, where
  their edges and connectors are drawn rather than written.
- The JetBrains settings page gained the optimiser **profile** selector it
  never had, alongside a link that hands every per-code choice back to the
  chosen profile.
- JetBrains diagnostics now carry their code, whether they are an optimiser
  rewrite or a defect, and what accepting a quick fix would write — the
  problems view previously showed only the message.

## Bug fixes

- Tcl files are syntax-highlighted in JetBrains again. The grammar shipped in
  the plugin but nothing registered it with the IDE.
- The JetBrains Compiler Explorer opens. Its webview was missing from every
  published plugin: the build extracted it on a best-effort basis and
  swallowed the failure, so the plugin shipped without it. The extraction is
  now a hard build failure.
- The JetBrains settings page scrolls, and its checkboxes reflow to the
  window instead of running off the right edge.
- Semantic highlighting refreshes when a spec pack changes. Editing a pack
  updated diagnostics and hover but left the colours stale until the buffer
  was touched.
- Editor navigation from the Compiler Explorer lands on the right character
  in files containing non-ASCII text. Explorer ranges were byte offsets fed
  to editors that count UTF-16, which agreed only for ASCII.
- A JetBrains IDE no longer force-enables optimisations the chosen profile
  disables. The plugin sent every per-code toggle as an explicit "on", which
  overrode the profile — so suggestions the default profile suppresses, such
  as constant propagation, appeared anyway.

## Improvements

- The VS Code extension and the JetBrains plugin are each about 24 MB
  smaller. Both bundled a second code editor and a WebAssembly language
  server that neither has loaded since they began using the host IDE's own
  editor.
- The optimiser profile list is generated for every editor from one
  definition, so a profile cannot exist in one editor and not another.
- The JetBrains settings page, README and marketplace description now mark
  the features no JetBrains IDE requests, and note the IDE version that
  brings each of the remaining ones.
- Visible spec selection in the registry is faster.

## Security and maintenance

- Code-scanning findings resolved.
- Continuous integration splits the language-server end-to-end suite across
  workers, skips work unaffected by a change, and reuses a green pull-request
  result when a release tag points at the same tree.

# v2.2.3

This stable patch completes the editor rollout that was blocked during 2.2.2,
removes a whole-server `didOpen` publication wedge, and includes the compiler,
runtime, Spec Studio, and CI fixes made since that tag.

## Reliability and editor delivery

- Live document publication no longer holds the edit-order or document locks
  while waiting for Salsa or the workspace index. Generation-checked,
  revision-tagged publication now cancels stale work and rolls back only its
  own obsolete index replacement, keeping unrelated requests responsive and
  preventing stale spans from crossing document revisions.
- The native VS Code extension suite now has deterministic coverage for the
  `didOpen` contention that wedged 2.2.2, including superseding edits, closes,
  dialect changes, index readers, rehoming, deletion, and workspace-symbol
  races.
- JetBrains settings generation gives every diagnostic section a unique Kotlin
  panel variable, restoring the plugin build and marketplace publication.
- Browser-host and native extension tests, front-end package gates, runner
  watchdogs, and targeted Rust smoke selection are more deterministic and
  cheaper to run.

## Compiler and runtime correctness

- Word values now retain the distinction between source spelling and evaluated
  value. Escaped substitution markers remain data, braced bracket text remains
  literal, and live unbraced substitutions in `switch` subjects and patterns
  contribute their variable and command-binding effects before dispatch.
- Nested substitutions in assignments and other word-valued operands now
  invalidate the right compiler facts without evaluating a word twice.
- Compiled Tcl units are revalidated after command mutation, and procedure
  bodies can be installed and dispatched as native WASM functions through the
  shared runtime table while preserving Tcl frame, result, depth, and error
  semantics.
- Rename, trace, coroutine, child-interpreter, namespace teardown, welded
  quote, and numeric-tower behaviour move closer to the corresponding C Tcl
  releases.

## Spec Studio and SpecTcl

- Spec Studio now treats packs as the top-level unit of work, supports several
  open commands, provides a focus-following documentation dock and setting
  examples, and exports the complete pack and generated Rust/stub files in one
  operation.
- Open `.tclspec` documents receive declaration outlines, durable loader
  notices, formatting coverage, include links, and spelling quick fixes from
  the same registry-backed language services used by the Studio.
- Exhaustive Rust and SpecTcl rendering still checks all 46,722
  dialect/command comparisons, but deduplicates shared immutable specs and
  batched evaluator work, reducing the two focused sweeps by roughly 87% and
  83% in the recorded warm runs.

## Security and maintenance

- Editor webviews validate message origins and keep paths out of shell command
  construction; uploaded report paths are contained and closed correctly.
- Dependency advisories were resolved, release-token scope was narrowed, and
  generated or vendored JavaScript is excluded from duplicate CodeQL scans.

# v2.2.2

This stable update adds first-class SslicTcl authoring, restores the native
container workflow, advances Tcl-to-WASM execution, and fixes parser,
analysis, runtime, and editor integration defects found after 2.2.1.

## New features

- `.sslictcl` TLS declarations are now a first-class authoring format. The
  server detects the extension or header and provides vocabulary-aware
  completion, hover, signature help, semantic tokens, folding, document
  symbols, and ranged `SSLIC*` diagnostics in editors and `tcl diag`. The
  loader supports the complete version 1 vocabulary, deterministic round
  trips, and separate policy evaluation without executing declaration files
  or retained predicate scripts.
- `tcl pkg discover` finds statically resolvable `package require` calls,
  reports dynamic and conditional cases for review, and can add proven
  dependencies to `tclpkg.tcl` with `--add`.
- `tcl docker` now generates Debian-based Dockerfiles that install Tcl, the
  native `tcl` CLI, and locked packages without Python. Release binaries are
  selected by architecture and verified against `SHA256SUMS`; Alpine is
  rejected when the generated image would require an unavailable musl build.
- The compiler and Rust WASM runtime gain runtime ABI v2 and proof-driven
  native lowering for the straight-line and expression/control-flow tiers.
  The `compwasm` and `explore` commands expose semantic code-generation
  passes through `--codegen-passes`, and Compiler Explorer can toggle and
  display the same registry-backed pass set.
- A C Tcl extension shim lets trusted host code run commands written against
  the supported object, result, conversion, and command-registration subset
  of the C Tcl API on the project engines without rewriting those commands.

## Improvements

- JimTcl is represented as a resolved dialect profile with its own command,
  expression, number, escape, and release surfaces instead of being treated
  as an alias for a Tcl release.
- SpecTcl 2.0 `environment` bodies are evaluated as scripts, so variables and
  loops can generate rows. Bundled EDA packs now own their environment
  declarations, and restyle directives resolve those environments through
  the same central profile catalogue.
- Binary extensions can declare packages they load implicitly, such as Tk,
  through `# tcl-lsp: package … provides …`, `[packages.provides]`, or the
  matching VS Code setting. Package availability, completion, hover, version
  checks, and diagnostics all consume the declared dependency graph.
- Resource-scoped package, BIG-IP version, and target settings now resolve
  field by field for each workspace folder and reach every analysis path,
  including recovery, disk indexing, re-indexing, fix-all, and unindexed
  buffers.
- VS Code and JetBrains can associate file extensions declared by loaded
  SpecTcl packs at runtime. JetBrains also supports the 2026.2 JCEF layout.
- Sublime is now a lightweight Package Control LSP helper using Sublime's
  built-in Tcl syntax, while Zed is an LSP-only extension that finds or
  downloads the matching native server.
- Disk re-indexing no longer holds the document lock. Spec Studio reuses one
  source index, generated files retain their timestamps when unchanged, and
  build and CI caches track the source inputs that actually affect outputs.

## Bug fixes

- Command and word boundaries, word substitutions, parse-error cuts, and
  incremental reparse decisions now come from shared lexer/segmenter owners.
  This fixes welded close-braces, stray closers, incomplete input, quoted and
  braced word distinctions, and substitutions nested at arbitrary depth.
- The Rust runtime parses all words in a command before substituting any of
  them, matching Tcl evaluation order, and improves numeric-tower, variable,
  trace, rename, interpreter, namespace, array, and completion-code behaviour.
- SSA, taint, and shimmer analysis now see reads inside nested command
  substitutions, preserve compatible numeric representations, and distinguish
  integer-only operators from general arithmetic. This closes diagnostics
  gaps where bracing or another substitution level previously hid a real
  read.
- Spec Studio no longer treats a word left outside a declaration block as an
  executable program.

# v2.2.1

This stable update broadens Linux compatibility and hardens the Rust runtime,
language intelligence, and editor delivery introduced in 2.2.0.

## Linux portability

- The prebuilt x86_64 and aarch64 GNU/Linux binaries now target a
  `GLIBC_2.28` ABI floor. Release CI builds them natively in UBI 8 and rejects
  any newer symbol imports before publishing.
- RISC-V uses Ubuntu 22.04's maintained packaged cross-toolchain and a
  `GLIBC_2.35` floor. EL8 did not ship RISC-V, so this keeps the toolchain
  minimal without inventing an unsupported 2.28 sysroot.
- Release CI starts the exact x86_64 release server across maintained Ubuntu,
  Debian, EL8/Oracle Linux, Amazon Linux, openSUSE, Fedora, and Arch containers.
  All four Linux programs (`tcl-lsp-server`, `tcl-mcp`, `tcl`, and `f5-query`)
  are checked at the producer and again after artifact fan-in.
- The build uses current Rust plus ordinary GCC/binutils: no Zig toolchain,
  downloaded libc, or statically bundled musl. Programs continue to use the
  host's maintained glibc and receive its security updates normally.
- Alpine and other non-glibc systems remain source-build targets. The
  separately published WASI server is unchanged and provides a libc-independent
  option for hosts that choose a WebAssembly runtime.

The portability change adds 29,328 bytes to the raw x86_64 server compared
with the former newest-glibc build. The paired Linux x64 VSIX grows by 12,654
bytes (0.024%). It adds no bytes to WASI or browser-WASM artifacts. In focused
measurements the glibc 2.28 build remained within noise of the newer-glibc
build, while the rejected static-musl experiment made the cold workspace scan
more than ten times slower.

## Tcl runtime and conformance

- TclVM namespace and ensemble behavior now preserves live token state and
  matches Tcl's command lifecycles more closely, including variable homes and
  pair-valued array access.
- Real Tcl 9.0.4 startup, package paths, and Tcltest loading were repaired and
  moved behind a focused conformance runner shared by the supported engines.
- Platform bootstrap, TclOO information/property dispatch, core grammar, and
  Tcl 9 array-index validation now use their central semantic owners rather
  than parallel implementations.

## Language intelligence and dialects

- Signature help no longer leaks from procedure parameter lists into procedure
  bodies.
- Inherited TclOO callback captures honor effective visibility, and the
  registry's callback inventory now fails when authored coverage is silently
  downgraded.
- iRulesLX navigation follows literal `ILX::call` and `ILX::notify` method
  names through `ILXServer.addMethod`, declared plugin workspaces, and their
  JavaScript definitions.
- Registry result typing can derive a type from the call itself. Dialect and
  SpecTcl availability now use explicit surface rows and profile points rather
  than an availability bitmask, improving package- and release-specific
  answers.

## Editors and transports

- The language server now ships as native stdio, WASI stdio, and browser-WASM
  transports. The universal VSIX carries the WASI fallback, and the VS Code web
  extension is tested in a browser extension host.
- The same VSIX set is published to Open VSX as well as the VS Code
  Marketplace.
- The Sublime Text package is platform-independent and downloads a
  checksum-pinned native server on demand.

# v2.2.0

**The 2.x line is out of preview.** After twenty-five `2.1.x` pre-releases, the
Rust rewrite becomes the default release and the default Marketplace install.
VS Code and JetBrains users on the stable channel move to 2.x without opting
in to anything; the pre-release and `eap` channels remain for the next
development line, and the 1.x line stays available on its existing tags.

Python is retired. The whole toolchain is native: the language server
(`tcl-lsp-server`), the `tcl` and `f5-query` CLIs, and the `tcl-mcp` MCP
server all ship as single-file binaries for every supported platform, and
installing or running them needs no Python runtime and no interpreter
bundle.

## Tk widgets, callbacks, and static preview

- The language server now builds a conservative static model of a Tk widget
  tree, driven entirely by the command registry. It models only what is
  recoverable from source without running Tcl: a variable or command
  substitution in a widget path is recorded as an uncertainty rather than
  guessed at, so the preview never invents a widget that the script would not
  create.
- Geometry-manager semantics are registry facts rather than hard-coded rules.
  `pack` and `grid` both claim a geometry container and cannot both propagate
  through one, while `place` manages content without claiming or resizing the
  container — modelled precisely instead of collapsed into a single
  mixed-manager heuristic.
- Widget coverage is substantially wider: `ttk::labelframe`, `ttk::scrollbar`
  and `ttk::toggleswitch` are newly modelled, and `ttk::treeview`,
  `ttk::notebook`, `ttk::combobox`, `text`, `spinbox`, `listbox`, `menu`,
  `send` and the core `tk` command all gained substantially deeper specs.
- The VS Code Tk preview panel renders the richer model — notebook tabs,
  treeview headings, listbox contents, menu items and toplevel titles — and
  shows an explicit badge where layout could not be determined statically,
  so an abstention is visible rather than silently drawn as an empty frame.

## TclOO callback navigation

- References, rename and code lenses now agree with each other on callback
  sites. A method used as a callback is found by all three providers, and the
  count on a lens matches what "find all references" returns.
- Callback prefixes are resolved through the shapes real code uses: prefixes
  built as lists around `self`, prefixes stored in a variable and used one hop
  later, `my`-based callbacks wrapped in a namespace, and inherited wrapped
  callbacks resolved across files.
- Where the receiver genuinely cannot be determined — an inherited callback
  cursor with no unique target — every provider abstains consistently instead
  of one of them guessing a method and the others disagreeing.

## Registry and Spec Studio

- A new `cargo xtask callback-inventory` gate generates and verifies a
  registry-backed inventory of every executable and callback-valued surface.
  Surfaces behind a resolver are retained as explicitly `dynamic` rows rather
  than having a position guessed from a function pointer.
- Command-prefix construction is a typed registry vocabulary
  (`BUILDS_COMMAND_PREFIX` / `WRAPS_COMMAND_PREFIX`), so consumers prove what
  a prefix expression evaluates to by following registry traits instead of
  matching on command names.
- `CommandSpec` carries structured side-effect metadata, feeding effect
  analysis from registry data rather than per-command branches in the
  analyser.
- Closed compiler vocabularies — traits, taint colours, side-effect targets —
  now own their worked examples as registry data. Adding a vocabulary item
  fails to compile until it has one, and Spec Studio, the Compiler Explorer
  and the editor's help panels all render the same example.
- Spec Studio gained inline help on catalogue items, registry-owned flow
  examples, and a clearer split between traits that mark a carrier and traits
  that describe flow.

## Improvements and fixes

- Taint analysis was substantially extended across the interprocedural and
  SSA paths, with the propagation rules and their tests grown to match.
- SpecTcl pack loading was hardened, and spec projections no longer disagree
  with the registry they were generated from.
- The workspace builds clean under Rust 1.98's tightened lint and
  documentation gates, and the dev tooling now audits the toolchain against
  the workspace requirement.
- Tk method lifecycle checks respect the documented version floors rather
  than reporting against the newest release.
- The Spec Studio browser tests drive Monaco's hover directly and tolerate its
  portalled widget, removing a class of flaky page tests.

# v2.1.24

**2.x alpha — pre-release channel.**

This prerelease makes the Spec Studio and Compiler Explorer reference surfaces
easier to navigate, keeps their embedded language tooling aligned with the
compiler registry, and strengthens the release path. It remains opt-in through
the VS Code Marketplace **pre-release** channel, the JetBrains Marketplace
**eap** channel, or the assets on this GitHub release. The stable **1.x** line
remains the default.

## Spec Studio and Compiler Explorer

- Compiler traits now have one typed, closed registry definition for their
  names, groups, author-facing documentation, and annotated examples. New or
  unknown trait groups fail at compile time, while Spec Studio and Compiler
  Explorer receive the same generated reference automatically.
- Spec Studio replaces the flat trait-label bucket with grouped, searchable
  toggles. Every help and reference entry includes a small Tcl example with
  callouts showing where the trait, taint rule, or other behaviour applies.
- Standalone web interfaces use Monaco exclusively, with the SpecTcl/Tcl 9
  language configuration, semantic highlighting, and hover available from the
  initial render. Editor extensions keep their native file tabs and place the
  Studio or Explorer beside them.

## Release delivery

- Every `v*` release tag now deploys the unified Pages site from the exact
  tagged commit, while branch deployments retain their path filtering. A drift
  gate protects the trigger and concurrency contract.
- Post-release installer verification now affirmatively installs and validates
  MCP and Claude skills in an isolated temporary home, including an offline
  checksum, protocol, version, skills, and cleanup regression test.

# v2.1.23

**2.x alpha — pre-release channel.**

This prerelease hardens the Rust-native compiler, runtimes, language server,
SpecTcl packs, and editor integrations. It remains opt-in through the VS Code
Marketplace **pre-release** channel, the JetBrains Marketplace **eap** channel,
or the assets on this GitHub release. The stable **1.x** line remains the
default.

## Tcl, compiler, and runtime correctness

- Tcl 8.x and Tcl 9.x `${...}` parsing now follows one release-aware rule
  across lexing, expressions, substitution, analysis, refactors, optimisation,
  code generation, and both execution engines. Nested Tcl 9 names no longer
  truncate or inherit an 8.x closing-brace rule.
- Namespace, ensemble, TclOO, variable, trace, list, and dictionary behaviour
  is aligned more closely with C Tcl. This includes prefix resolution,
  namespace teardown, export/import options, element references, trace order,
  last-value-wins dictionaries, and command-binding-aware constant folding.
- Compiler and analyser fixes cover quoted whole-command evaluation, braced
  loop lists, lambda and untyped-body fall-through, computed metaclasses,
  versioned command arguments, and deeply nested source walks without stack
  overflow.

## Language server, SpecTcl, and editors

- Diagnostic publishing now uses a persistent, latest-wins per-URI mailbox and
  performs client I/O outside document-ordering locks. A stalled publish can no
  longer freeze edits and unrelated requests across the language-server
  session; retained telemetry makes any residual scheduler stall
  self-diagnosing.
- Cross-file analysis no longer strands callers on W123 while a definition is
  opening, or repeatedly re-wakes a deleted-on-disk buffer after facts move.
  Extension-host liveness verdicts now distinguish load, document-pipeline
  stalls, and whole-server wedges with process and thread evidence.
- SpecTcl packs gain versioned arity, per-argument lifecycle rows, ambient
  package versions, robust malformed-pack notices, deterministic collision
  handling, and live pack-declared file-extension registration. VS Code keeps
  user associations intact while adding and retiring pack associations.
- Editor language IDs, filename patterns, and dialect associations now come
  from the shared catalogue, closing drift across VS Code, JetBrains, Sublime,
  and the command-line tools.

## WebAssembly and delivery

- The browser language server uses a JavaScript-backed clock instead of native
  time primitives that trap in WebAssembly, and the import-free VM build stays
  import-free.
- Pull requests now build and execute the browser language-server WebAssembly
  target, including its complete local Cargo dependency closure, so Pages-only
  failures are caught before merge.
- The workspace is clean on Rust 1.98, runtime formatting is part of the Rust
  gate, and generated and satellite WebAssembly surfaces have stronger drift
  and real-link coverage.

# v2.1.22

**2.x alpha — pre-release channel.**

This maintenance prerelease carries forward v2.1.21 with refreshed release
performance measurements and the portable source-data build tooling.

## Engineering and delivery

- Release verification remains portable across GNU and BSD host utilities,
  including the PEM source-data generation path.

For the complete feature list, see the [v2.1.21 release notes](https://github.com/bitwisecook/tcl-lsp/releases/tag/v2.1.21).

# v2.1.21

**2.x alpha — pre-release channel.**

This maintenance prerelease carries forward the v2.1.20 Rust-native compiler,
analyser, language server, runtime, and editor tooling while fixing the release
packaging path for the embedded Spec Studio.

## Engineering and delivery

- VS Code and JetBrains release jobs now install the pinned
  `wasm-bindgen-cli` and stable Rust toolchain required to build the embedded
  language-server worker, so both editor artefacts are produced reliably.

For the complete feature list, see the [v2.1.20 release notes](https://github.com/bitwisecook/tcl-lsp/releases/tag/v2.1.20).

# v2.1.20

**2.x alpha — pre-release channel.**

This release advances the Rust-native compiler, analyser, language server,
runtime, and extension tooling. It remains opt-in through the VS Code
Marketplace **pre-release** channel, the JetBrains Marketplace **eap** channel,
or the assets on this GitHub release. The stable **1.x** line remains the
default.

## Compiler and runtime correctness

- Optimisation now respects dynamic variable observation, trace state,
  executable control-flow edges, computed names, frame reach, and NaN-sensitive
  comparisons. This closes a batch of silent-miscompile cases while retaining
  guarded fast paths when their proofs hold.
- Tcl release selection now drives lexing, escape decoding, expression
  operators and numerals, formatting, command availability, compilation, and
  host execution end to end. Tcl 8.4 through 9.1 programs no longer inherit
  syntax or built-ins from the host's default release.
- Shared syntax owners now handle substitution literals, parameter lists,
  word closers, case-list layouts, expression numeral boundaries, comments,
  and iRules event regions. Compiler, analyser, formatter, diagram, and LSP
  consumers use those facts instead of maintaining divergent parsers.
- The virtual machine preserves command-surface and profile identity through
  aliases, hide/expose, rename, imports, coroutines, child interpreters, traces,
  and cached bytecode. Switch, try/return, expression, and host-fallback paths
  now retain their exact Tcl completion and dialect behaviour.

## Language server, iRules, and extensibility

- iRules event discovery, symbols, semantic tokens, comments, selection,
  diagnostics, and compilation now share top-level, registry-resolved event
  boundaries. Nested or unreachable declarations are excluded, exact command
  identity survives aliases, and conflicting event priorities are diagnosed.
- Dialect strings are resolved once at CLI and LSP ingress and carried as typed
  profiles. Editor dialect choices and lexical grammars are generated from the
  same registry and syntax owners for VS Code, JetBrains, and Sublime.
- Registry lifecycle facts model Tcl startup globals for W210 without hiding
  genuine undefined locals or values invalidated by `unset`. Other LSP
  features now consume shared case, frame, reference, and embedded-language
  contracts, including canonical Windows diagnostic URIs.
- Project SpecTcl packs apply consistently across the CLI and VS Code, with
  version ranges and release history enforced throughout their lifecycle. Spec
  Studio gains native editor hosts, import/export provenance, formatting,
  highlighting, and a Monaco-backed Pack DSL client whose LSP readiness is
  explicitly verified.

## BIG-IP and TLS assurance

- A new safe, non-executing SslicTcl engine models certificates, keys, chains,
  trust programmes, protocols, ciphers, HSTS, endpoint evidence, nginx,
  OpenSSL, and testssl.sh input. Its pinned Chromium and Trust Stores
  Observatory data is embedded with deterministic provenance and offline
  verification.
- BIG-IP reports now project effective client- and server-SSL configuration,
  correlate certificate and key material, validate object references, and
  surface TLS assurance and chain findings across native, compatibility, and
  WebAssembly outputs. Unknown evidence remains explicitly unknown rather than
  receiving an optimistic grade.

## Engineering and delivery

- The native installer is stricter and more portable, including archive
  verification, platform selection, upgrade behaviour, and a broader harness.
  CI cache-warming and VS Code test downloads are corrected and faster.
- New owner-resolution, editor-generator, documentation-link, diagnostic-tag,
  iRule-test-data, and tooling drift gates keep generated assets and semantic
  contracts aligned with their Rust sources of truth.
- Differential-fuzz campaigns now pin one Tcl release across both engines and
  replay it from durable, race-safe finding records, preventing deliberate
  cross-release differences or incomplete record pairs from being reported as
  findings.

## Performance across the 2.x releases

These graphs cover every measured `2.x` release from `v2.1.0` through
`v2.2.0`, run by `scripts/perf/` against a pinned 113-file corpus (scope
`small`, revision `1`). The corpus, scope, and revision are fixed across the
whole series, so the lines are comparable with each other.

**`2.2.0` is this release**: it is the bright-blue line in the memory and CPU
graphs and the rightmost bar in each wall-time group. Earlier releases are
drawn in grey and fade with age.

The series spans more than one measurement host — Apple M1 Max (darwin-arm64);
AMD EPYC 9V74 80-Core Processor (linux-x86_64); AMD EPYC 7763 64-Core
Processor (linux-x86_64); Apple M5 Max (darwin-arm64); Intel(R) Xeon(R)
Processor @ 2.10GHz (linux-x86_64). Wall time and CPU are properties of the
machine as much as of the build, so compare within a host era rather than
reading the boundary as a product change. Resident memory is far less
host-sensitive.

### Resident memory

![Resident memory across the 2.x releases](https://github.com/bitwisecook/tcl-lsp/releases/download/v2.2.0/perf-memory.svg)

### CPU utilisation

![CPU utilisation across the 2.x releases](https://github.com/bitwisecook/tcl-lsp/releases/download/v2.2.0/perf-cpu.svg)

### Per-check wall time

![Per-check wall time across the 2.x releases](https://github.com/bitwisecook/tcl-lsp/releases/download/v2.2.0/perf-walltime.svg)

[Benchmark table and method
notes](https://github.com/bitwisecook/tcl-lsp/releases/download/v2.2.0/perf-summary.md)
— the raw result JSON is attached to this release as `perf-2.2.0.json`.
