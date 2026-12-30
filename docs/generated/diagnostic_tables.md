### Diagnostic Codes

| Code | Section | Description | Default |
|------|---------|-------------|---------|
| E001 | error | Missing dispatch word — e.g. bare `string` without a subcommand, or `$obj` with no TclOO method. | ✓ |
| E002 | error | Too few arguments for command. | ✓ |
| E003 | error | Too many arguments for command. | ✓ |
| E004 | error | Malformed `if` command — missing clauses or extra words after `else`. | ✓ |
| E005 | error | Wrong argument-count shape for command — an in-range count that doesn't fit the command's key/value-pair or paired-argument pattern (e.g. an odd `dict create` tail, an unpaired `foreach` list, or a `switch` count matching neither its shorthand nor its pattern/body-pair form). | ✓ |
| E006 | error | Invalid literal formal-parameter list — Tcl cannot create the procedure or method. | ✓ |
| E007 | error | The selected Tcl variable is constant and cannot be written. | ✓ |
| E100 | error | Unmatched `]` — missing opening `[`? | ✓ |
| E101 | error | Missing `{` after `switch` — case bodies follow without braces. | ✓ |
| E102 | error | Unmatched `}` — missing opening `{`? | ✓ |
| E103 | error | Missing `}` — a nested body consumed this closing brace. | ✓ |
| E200 | error | Unterminated command — the parser could not tell where it ends (missing `]` / `"` / `}`). | ✓ |
| E201 | error | Unterminated command substitution — missing close bracket `]`. | ✓ |
| E202 | error | Unterminated double-quoted string — missing closing `"`. | ✓ |
| E203 | error | Unterminated braced word — missing closing `}`. | ✓ |
| E204 | error | Extra characters after the close brace of a `${name}` variable reference. | ✓ |
| E205 | error | Extra characters after the close quote in a variable name. | ✓ |
| E206 | error | Missing close brace for a `${name}` variable reference. | ✓ |
| E207 | error | Nesting depth exceeds the analysis limit — diagnostics past this point are not collected (matches Tcl's own `interp recursionlimit` error, but reported as a diagnostic rather than a runtime error). | ✓ |
| E208 | error | Invalid literal regular expression. | ✓ |
| E209 | error | Malformed literal iRules expression. | ✓ |
| W001 | warning | Unknown subcommand. | ✓ |
| W002 | warning | Command is disabled in active dialect profile. | ✓ |
| W003 | warning | Expression operator not available in active dialect. | ✓ |
| W004 | warning | Command option is not available in the active dialect. | ✓ |
| W100 | warning | Unbraced expression argument — prevents byte-compilation and risks double substitution. Escalates to Error when the argument provably contains a substitution. | ✓ |
| W104 | warning | String concatenation for list building — use `lappend` instead. | ✓ |
| W105 | warning | Unbraced code block argument. Escalates to Error when the block provably contains a substitution (double-substitution risk). | ✓ |
| W106 | warning | Dangerous unbraced `switch` body — risks double substitution. | ✓ |
| W107 | warning | Source is not valid UTF-8 — ill-formed bytes were replaced with U+FFFD before analysis, so the analysed text is not the file on disk. | ✓ |
| W108 | warning | Non-ASCII characters in token content. | ✓ |
| W109 | warning | Source does not look like UTF-8 text — it appears to be UTF-16/UTF-32 or binary; the rest of the analysis abstains rather than reporting findings derived from mis-decoded bytes. | ✓ |
| W110 | warning | Use `eq`/`ne` instead of `==`/`!=` for string comparison. | ✓ |
| W111 | warning | Line exceeds maximum length (see `tclLsp.style.lineLength`). | ✓ |
| W112 | warning | Trailing whitespace. | ✓ |
| W113 | warning | Procedure shadows built-in command. | ✓ |
| W114 | warning | Redundant nested `[expr {...}]` — already in expression context. | ✓ |
| W115 | warning | Backslash-newline in comment silently swallows the next line. | ✓ |
| W116 | warning | Stub command shadows built-in command. | ✓ |
| W117 | warning | Stub expression definition shadows built-in function or operator. | ✓ |
| W118 | warning | Inconsistent line endings. | ✓ |
| W120 | warning | Command used without a corresponding `package require`. | ✓ |
| W121 | warning | Subnet mask has non-contiguous bits. | ✓ |
| W124 | warning | Invalid IP address literal. | ✓ |
| W125 | warning | Orphaned control-flow keyword used as standalone command. | ✓ |
| W126 | warning | Non-channel value in channel argument position. | ✓ |
| W127 | warning | Value not in the command's allowed set. | ✓ |
| W128 | warning | Command called after it was renamed or deleted earlier in this file; the call falls through to the `unknown` handler. | ✓ |
| W129 | warning | Command is hidden in a safe interpreter — the call raises `invalid command name` unless it is exposed or reached via `interp invokehidden`. | ✓ |
| W135 | warning | Command requires a newer package version than the resolved `package require`. | ✓ |
| W136 | warning | Option requires a newer package version than the resolved `package require`. | ✓ |
| W137 | warning | Argument value requires a newer Tcl version than the dialect provides. | ✓ |
| W138 | warning | Format/scan conversion requires a newer Tcl version than the dialect provides. | ✓ |
| W139 | warning | Command/option retired at the resolved package version — the retiring release is exclusive, so the item is gone from that release onward. | ✓ |
| W140 | warning | `interp eval` / `interp` subcommand targets an interpreter path never created in this file — the call raises `could not find interpreter` at run time. | ✓ |
| W141 | warning | Option value fails a declared shape/content check (e.g. `-errorstack` must be an even-sized list) — the option-value sibling of W127 for a value that is structurally malformed rather than outside a closed set. | ✓ |
| W142 | warning | Command invalid in its current lexical/dispatch context (e.g. `return` with arguments directly inside an iRules event body). | ✓ |
| W143 | warning | Direct call into a private `::tcl::` implementation namespace (e.g. `::tcl::dict::create`) — use the public ensemble command instead (`dict create`). | ✓ |
| W144 | warning | Command/subcommand/option/argument value is deprecated at the resolved package or Tcl-core version — still available, but the registry records a deprecating release. | ✓ |
| W145 | warning | Ambiguous keyword abbreviation — the prefix matches more than one subcommand or option, which is a runtime error in Tcl. | ✓ |
| W146 | warning | Literal argument violates a registry-declared relationship or member set (for example, a trace operation list contains an operation invalid for its trace type). | ✓ |
| W147 | warning | Mutually exclusive command options were supplied together. | ✓ |
| W148 | warning | Numeral spelling is not accepted by the document's resolved Tcl release. | ✓ |
| W149 | warning | Argument count matches a different release of the command's signature — the call fits a version window other than the one the resolved package floor selects. | ✓ |
| W150 | warning | Not available across the project's declared version-target range — the item resolves at the primary target but is missing from one or more declared targets (range targeting). | ✓ |
| W151 | warning | Numeral changes meaning or validity across the project's declared version-target range — e.g. a leading-zero literal is octal under Tcl 8.x targets and decimal under 9.0. | ✓ |
| W152 | warning | A registry-declared option relation is unmet — an option or argument the call supplied requires a companion option or argument it did not (`-command` without `-channel`), or the invocation supplies none of a required set. | ✓ |
| W153 | warning | A valid `# tcl-lsp:` stub directive is outside a `stubs-begin` / `stubs-end` block and has no effect. | ✓ |
| W154 | warning | Unparenthesised operator mix with no shared reading convention groups differently from how it reads — a comparison, arithmetic or other bitwise operator under `&`/`|`/`^`, arithmetic under a shift, a comparison chain, `!` before a comparison or bitwise operator, `&&` inside `||`, arithmetic as a `?:` condition, or `-` as the base of `**`. | ✓ |
| W156 | warning | Value `binary scan` or `scan` stores as a signed integer compared with a constant outside the signed range — the comparison always has the same outcome; read it unsigned (a `u` field suffix, an `l` scan size), mask it (`$v & 0xff`) or compare with the signed value. | ✓ |
| W159 | warning | TclOO operation that Tcl refuses every time — a class among its own superclasses or mixins, a superclass that is not a class, a name that is already in use, a bad slot operation, variable or property declaration, a call after `destroy`, or a `next` with nothing left to call. | ✓ |
| W200 | warning | Unsigned (`u`) suffix on a `binary format`/`binary scan` field requires a newer Tcl release. | ✓ |
| W201 | warning | Manual path concatenation — use `file join` instead. | ✓ |
| W202 | warning | `binary format`/`binary scan` field letter requires a newer Tcl release — `t`, `n`, `m`, `r`, `R`, `q` and `Q` arrive in Tcl 8.5. | ✓ |
| W230 | warning | Constant list index out of range — lindex/lrange/lreplace silently return empty or clamp. | ✓ |
| W231 | warning | Constant list index out of range — lset raises a runtime error. | ✓ |
| W232 | warning | Constant string index out of range — string index/range/replace/insert silently return empty or no-op. | ✓ |
| W233 | warning | Division or modulo by a provably-zero divisor — raises 'divide by zero' at runtime. | ✓ |
| W240 | warning | Loop condition is a constant false — body never executes. | ✓ |
| W241 | warning | Loop is provably infinite — constant-true condition with no break/return, zero/wrong-direction counter step. | ✓ |
| W250 | warning | Instantiating an `oo::abstract` class — abstract classes cannot be created directly; use a concrete subclass. | ✓ |
| W308 | warning | Unknown TclOO method — the method is not defined on the receiver's statically-known class or any of its superclasses. | ✓ |
| W314 | warning | Definition has no absolute (fully-qualified) name — an all-colon name or namespace segment (e.g. a proc or namespace named `:`) is reachable only by relative lookup. | ✓ |
| W315 | warning | Class or object definition cannot run — a `deletemethod`/`renamemethod` names a member that does not exist on the side it is scoped to (for `oo::objdefine`, on the object's own table), or renames onto a name already taken, which aborts the whole definition. | ✓ |
| W316 | warning | Wildcard separator or bracket expression in an address or hostname regex. | ✓ |
| W317 | warning | Regular-expression replacement refers to a capture group that does not exist or can never participate. | ✓ |
| W318 | warning | A regular-expression assertion cannot hold in its branch. | ✓ |
| W320 | warning | Every subject matched by this switch regex arm is matched by an earlier arm. | ✓ |
| W210 | variable | Variable read before set. | ✓ |
| W211 | variable | Variable set but never used. | ✓ |
| W212 | variable | Variable substitution where name expected (`set $x 1`, `incr $x`, `info exists $x`, etc.); the `[set $name]` indirect read is exempt. | ✓ |
| W213 | variable | Variable may not exist — use `unset -nocomplain` to suppress the error. | ✓ |
| W214 | variable | Unused proc parameter — argument is declared but never read in the procedure body. | ✓ |
| W215 | variable | Variable name unreachable via $-substitution (creatable via set/info exists/upvar but no $-form can read it). | ✓ |
| W216 | variable | Broken brace-form array element reference — ``${arr}(x)`` parses as scalar+literal, ``${arr($foo)}`` does not substitute the index. | ✓ |
| W217 | variable | `unset` unsets nothing — every argument is consumed as an option (`-nocomplain` / `--`); prefix a `-`-named variable with `--`. | ✓ |
| W218 | variable | `args` in a non-final parameter position is an ordinary parameter — it only collects the rest as the last formal. | ✓ |
| W220 | variable | Dead store — variable set but overwritten before use. | ✓ |
| W101 | security | `eval` with string concatenation — code injection risk. | ✓ |
| W102 | security | `subst` on variable input — code injection risk. | ✓ |
| W103 | security | `open` with pipeline `|` — command injection risk. | ✓ |
| W300 | security | `source` with variable argument — code execution risk. | ✓ |
| W301 | security | `uplevel` with string-built script — injection risk. | ✓ |
| W302 | security | `catch` without result variable — errors are silently swallowed. | ✓ |
| W303 | security | Ambiguous unbounded regex repetition merits a matching-cost review (ReDoS). | ✓ |
| W304 | security | Missing option terminator `--` on option-bearing commands. | ✓ |
| W305 | security | Bidirectional formatting control character in source (Trojan Source) — the code renders to a reviewer in a different order from the one it is parsed and executed in. | ✓ |
| W306 | security | Substitution in literal-expected argument position. | ✓ |
| W307 | security | Non-literal command name — variable or command substitution as command. | ✓ |
| W309 | security | `eval`/`uplevel` with `subst` — double substitution risk. | ✓ |
| W310 | security | Hardcoded credential in a password/auth argument — store secrets outside source. | ✓ |
| W311 | security | Channel set to `-encoding binary` with a non-binary `-translation` — may corrupt data or enable encoding-differential attacks. | ✓ |
| W312 | security | `interp eval` with multiple or unbraced script words — concatenated like `eval`, injection risk. | ✓ |
| W313 | security | Destructive file operation with variable path — path-traversal risk. | ✓ |
| H300 | hint | Possible paste error — repeated assignment to same variable with same value. | ✓ |
| H301 | hint | Command used above the `package require` that provides it — the file reads top-down as if the package were not yet loaded, though Tcl only resolves the name when the call runs. | ✓ |
| I230 | hint | Constant branch condition — the alternate branch is provably unreachable. | ✓ |
| I231 | hint | Constant switch arm condition — the arm is provably unreachable. | ✓ |
| W123 | hint | Unresolved command — not found in registry, user procs, or `unknown` handler. | ✓ |
| W155 | hint | Unparenthesised operand whose other grouping gives a different result (any non-associative mix, such as `$a - $b + $c`, `$a + $b * $c` or `$a == 1 && $b`) — off by default, for code that makes every grouping explicit. | ✗ |
| W242 | hint | Loop termination cannot be proven — counter not provably modified by the loop body or step. | ✗ |
| W319 | hint | A regular-expression alternation includes an explicitly empty branch. | ✓ |
| S100 | shimmer | Single shimmer outside a loop — object internal representation changed. | ✓ |
| S101 | shimmer | Shimmer inside a loop body — per-iteration representation conversion cost. | ✓ |
| S102 | shimmer | Variable oscillates between two types across loop iterations. | ✓ |
| S103 | shimmer | Mutation of a potentially shared value copies it — Tcl duplicates a shared value before a `lappend`/`lset`/`dict` write. | ✓ |
| S110 | shimmer | Byte-array value coerced to a string by a string operation — binary representation corrupted. | ✓ |
| T100 | taint | Tainted data flows into a dangerous sink: `eval`/`uplevel`/`subst`/unbraced-`expr`/`exec` (code-execution); braced `expr` operands (numeric/type-coercion). | ✓ |
| T101 | taint | Tainted data flows into an output command (`puts`). | ✓ |
| T102 | taint | Tainted data in option position without `--` terminator — option injection risk. | ✓ |
| T103 | taint | Tainted data in a `regexp`/`regsub` pattern — regex-injection or ReDoS risk. | ✓ |
| T104 | taint | Tainted data in a network-address argument (e.g. `socket`) — SSRF risk. | ✓ |
| T105 | taint | Tainted data in a cross-interpreter eval subcommand (`interp eval`/`invokehidden`) — code-execution risk. | ✓ |
| T106 | taint | Already-encoded value passed through a command that re-encodes it — double-encoding. | ✓ |
| TK1001 | tk | Geometry-manager conflict — `pack` and `grid` used on the same parent. | ✓ |
| TK1002 | tk | Widget path references a non-existent parent widget. | ✓ |
| TK1003 | tk | Unknown option for a widget command. | ✓ |
| IRULE1001 | irules | Command invalid or ineffective in this iRules event. | ✓ |
| IRULE1002 | irules | Unknown iRules event name. | ✓ |
| IRULE1003 | irules | Deprecated iRules event. | ✓ |
| IRULE1004 | irules | Explicit event priority required by the registry policy. | ✓ |
| IRULE1005 | irules | Data event without its required registered collection operation. | ✓ |
| IRULE1006 | irules | Payload access without its required registered collection operation. | ✓ |
| IRULE1007 | irules | Collection without its required registered release operation on the same connection side. | ✓ |
| IRULE1008 | irules | `*::release` without a matching `*::collect` on the same connection side. | ✓ |
| IRULE1009 | irules | iRules event priority is outside the allowed range. | ✓ |
| IRULE1201 | irules | HTTP command used after `HTTP::respond`/`HTTP::redirect`. | ✓ |
| IRULE1202 | irules | Multiple `HTTP::respond`/`HTTP::redirect` on different branches. | ✓ |
| IRULE2001 | irules | Deprecated `matchclass` — use `class match` instead. | ✓ |
| IRULE2002 | irules | Deprecated iRules command. | ✓ |
| IRULE2003 | irules | Unsafe iRules command. | ✓ |
| IRULE2004 | irules | Command refused by the iRules rule compiler at load — present in TMM's interpreter and reachable via `eval` at runtime. | ✓ |
| IRULE2101 | irules | Regular-expression performance or simplification in a high-frequency event. | ✓ |
| IRULE2102 | irules | Separate iRules switch pattern and body arguments. | ✗ |
| IRULE2201 | irules | iRule source exceeds the BIG-IP size limit. | ✓ |
| IRULE5001 | irules | Ungated `log` in a high-frequency event. | ✓ |
| IRULE5002 | irules | `drop`/`reject`/`discard` without `event disable all` or `return`. | ✓ |
| IRULE5003 | irules | Loop condition `$x != 0` can skip zero when decremented past it — use `$x > 0`. | ✓ |
| IRULE5004 | irules | `DNS::return` without `return`. | ✓ |
| IRULE5005 | irules | Direct proc invocation without `call` — use `call proc_name`. | ✓ |
| IRULE5006 | irules | Top-level-only command used inside a nested body. | ✓ |
| IRULE5007 | irules | Executable command used on iRules' declaration-only top level. | ✓ |
| IRULE6001 | irules | `global`/`::`-qualified variable forces CMP compatibility mode, pinning the virtual server to one TMM — use `static::`. | ✓ |
| IRULE2005 | irules_security | iRules command form covered by an F5 security advisory. | ✓ |
| IRULE3001 | irules_security | Tainted data in HTTP response body. | ✓ |
| IRULE3002 | irules_security | Tainted data in HTTP header or cookie value. | ✓ |
| IRULE3003 | irules_security | Tainted data in `log` command — log injection risk. | ✓ |
| IRULE3004 | irules_security | Tainted data in an `HTTP::redirect` URL — open-redirect risk. | ✓ |
| IRULE3101 | irules_security | `HTTP::uri`/`HTTP::path` set to value not provably starting with `/`. | ✓ |
| IRULE3102 | irules_security | `HTTP::path`/`HTTP::uri`/`HTTP::query` getter used without `-normalized`. | ✓ |
| IRULE3103 | irules_security | Manual split/match of an un-normalised URI getter — parse-differential / traversal risk. | ✓ |
| IRULE4001 | irules_variable | Write to `static::` variable outside `RULE_INIT`. | ✓ |
| IRULE4002 | irules_variable | Generic `static::` variable name — collision likely across iRules. | ✓ |
| IRULE4003 | irules_variable | Variable scoping concern across events. | ✓ |
| IRULE4004 | irules_variable | Constant `set` in per-request event could be hoisted to an earlier once-per-connection event. | ✓ |
| IRULE4005 | irules_variable | Potential race — `static::` variable written outside `RULE_INIT` and read in another event. | ✓ |
| IRULE4006 | irules_variable | Per-request handler decodes the same value twice. | ✓ |
| BIGIP6001 | bigip | iRule references a data group not found in the configuration. | ✓ |
| BIGIP6002 | bigip | iRule references a pool not found in the configuration. | ✓ |
| BIGIP6003 | bigip | Virtual server references an iRule that is not defined in the configuration. | ✓ |
| BIGIP6004 | bigip | An attached iRule uses HTTP:: or SSL:: commands without the matching virtual-server profile. | ✓ |
| BIGIP6005 | bigip | Virtual server references a pool that is not defined in the configuration. | ✓ |
| BIGIP6006 | bigip | Data group is defined but not referenced by any iRule in the configuration. | ✓ |
| BIGIP6007 | bigip | iRule references an SNAT pool not found in the configuration. | ✓ |
| BIGIP6008 | bigip | Pool has no members defined. | ✓ |
| BIGIP6009 | bigip | Virtual server has a duplicate iRule attachment. | ✓ |
| BIGIP6010 | bigip | An attached iRule uses a persistence profile that is not attached to the virtual server. | ✓ |
| BIGIP6011 | bigip | IP-type data group contains an invalid IP address or network record. | ✓ |
| BIGIP6012 | bigip | Attached iRules handle the same event at the same effective priority. | ✓ |
| BIGIP6013 | bigip | A registry-declared BIG-IP object reference could not be resolved. | ✓ |
| BIGIP6014 | bigip | A BIG-IP object declaration duplicates another object of the same kind and path. | ✓ |
| BIGIP6015 | bigip | A literal address is invalid for its BIG-IP configuration or iRules grammar. | ✓ |
| BIGIP6038 | bigip | An iRule event requires a profile that is not active on its virtual server. | ✓ |
| BIGIP6039 | bigip | A virtual server attaches incompatible profile types. | ✓ |
| BIGIP6040 | bigip | An HTTP request read can follow response commitment in an earlier handler. | ✓ |
| BIGIP6041 | bigip | An HTTP URI or header value read in a timer callback requires a cached HTTP header. | ✓ |
| BIGIP6042 | bigip | An HTTP request collector can lower an earlier pending collection and raise ERR_ARG. | ✓ |
| BIGIP6043 | bigip | An iRule data-group prefix search can return different values depending on record order. | ✓ |
| BIGIP6044 | bigip | HTTP retry can re-enter a response handler without an in-rule limit. | ✓ |
| BIGIP6045 | bigip | An iRule exact search materializes all names of a data group. | ✓ |
| BIGIP6046 | bigip | A bare load-balancer reselection can choose the same pinned member after a failure. | ✓ |
| BIGIP6047 | bigip | A member read in LB_FAILED observes the failed member before queued reselection takes effect. | ✓ |
| IAPP7001 | bigip | iApp implementation references a presentation field that is not defined. | ✓ |
| IAPP7002 | bigip | iApp presentation field is never referenced by the implementation. | ✓ |
| IAPP7003 | bigip | iApp presentation `#include` file could not be resolved. | ✓ |
| XC100 | xc | iRule construct translates to an XC configuration object. | ✓ |
| XC101 | xc | iRule construct translates to an XC L7 route. | ✓ |
| XC102 | xc | iRule construct translates to an XC service policy rule. | ✓ |
| XC103 | xc | iRule construct translates to an XC header action. | ✓ |
| XC105 | xc | iRule data-group match translates to an XC service policy rule — each data-group entry may need a rule of its own. | ✓ |
| XC106 | xc | iRule construct translates to an XC WAF exclusion rule. | ✓ |
| XC107 | xc | No XC action needed — the iRule construct is already XC's default behaviour. | ✓ |
| XC200 | xc | Construct is only partially translatable — the match criteria cannot be determined statically. | ✓ |
| XC201 | xc | iRules event has no XC equivalent — the whole event handler is untranslatable. | ✓ |
| XC203 | xc | Conditional logic is only partially translatable — review the XC match criteria manually. | ✓ |
| XC250 | xc | iRules event maps to a separate XC feature rather than to this configuration. | ✓ |
| XC300 | xc | Dynamic or procedural construct has no XC equivalent — consider App Stack for this logic. | ✓ |
| XC301 | xc | L4/protocol-specific command has no XC equivalent — consider App Stack for this logic. | ✓ |
| SSLIC1001 | sslictcl | SslicTcl declaration is not valid Tcl syntax or has an unclosed delimiter. | ✓ |
| SSLIC1002 | sslictcl | SslicTcl declaration uses substitution or argument expansion; the vocabulary is declarative. | ✓ |
| SSLIC1003 | sslictcl | SslicTcl document is missing its `sslictcl VERSION` header. | ✓ |
| SSLIC1004 | sslictcl | SslicTcl document declares its `sslictcl` header more than once. | ✓ |
| SSLIC1005 | sslictcl | SslicTcl declaration has the wrong number of words. | ✓ |
| SSLIC1006 | sslictcl | SslicTcl declaration body must be a braced literal. | ✓ |
| SSLIC1007 | sslictcl | SslicTcl closed block contains an unknown member. | ✓ |
| SSLIC1008 | sslictcl | SslicTcl declaration duplicates an earlier declaration of the same kind and name. | ✓ |
| SSLIC1009 | sslictcl | SslicTcl value is outside its declared domain. | ✓ |
| SSLIC1010 | sslictcl | SslicTcl declaration is missing a required member. | ✓ |
| SSLIC1011 | sslictcl | SslicTcl declaration references a name that is not declared. | ✓ |
| SSLIC1012 | sslictcl | SslicTcl declaration combines mutually exclusive members. | ✓ |
| SSLIC1101 | sslictcl | SslicTcl unknown declaration preserved as an extension. | ✓ |
| SSLIC1102 | sslictcl | SslicTcl document vocabulary is newer than this build supports; unknown declarations are preserved. | ✓ |
| SSLIC1103 | sslictcl | SslicTcl `predicate` body is retained but never evaluated in vocabulary 1. | ✓ |
| W130 | tclpkg | tclpkg.tcl requires package but it is not in tclpkg.lock — run 'tcl pkg install'. | ✓ |
| W131 | tclpkg | tclpkg.lock is out of sync with tclpkg.tcl — run 'tcl pkg install'. | ✓ |
| W132 | tclpkg | tclpkg.lock integrity mismatch — CAS hash differs from lockfile. | ✓ |
| W133 | tclpkg | tclpkg.tcl directive not permitted in safe mode. | ✓ |
| W134 | tclpkg | Package resolved but no pkgIndex.tcl found — 'package require' will fail at runtime. | ✓ |

### Optimisation Codes

| Code | Category | Description | readability | standard | full |
|------|----------|-------------|:-----------:|:--------:|:----:|
| O100 | constant_folding | Propagate constant variables into expressions and command arguments. |  | ✓ | ✓ |
| O101 | constant_folding | Fold constant integer expressions. |  | ✓ | ✓ |
| O102 | constant_folding | Forward a variable's single reaching literal load to its use sites. |  | ✓ | ✓ |
| O103 | constant_folding | Fold static procedure calls using interprocedural summaries. |  | ✓ | ✓ |
| O104 | pattern | Fold static string build chains into a single assignment. |  | ✓ | ✓ |
| O105 | constant_folding | Propagate constants into variable references and detect redundant computations (GVN/CSE). |  | ✓ | ✓ |
| O106 | code_motion | Hoist loop-invariant computations. |  |  | ✓ |
| O107 | dce | Eliminate unreachable dead code. |  |  | ✓ |
| O108 | dce | Eliminate transitively dead code. |  |  | ✓ |
| O109 | dce | Eliminate dead stores. |  |  | ✓ |
| O110 | constant_folding | Canonicalise expressions (InstCombine). |  | ✓ | ✓ |
| O111 | readability | Brace expression performance hints (paired with W100). | ✓ | ✓ | ✓ |
| O112 | dce | Eliminate constant-condition compound statements. |  |  | ✓ |
| O113 | constant_folding | Strength-reduce expressions (`x**2` → `x*x`, `x%8` → `x&7`). |  | ✓ | ✓ |
| O114 | readability | Recognise `incr` idiom (`set x [expr {$x + N}]` → `incr x N`). | ✓ | ✓ | ✓ |
| O115 | readability | Remove redundant nested `[expr {...}]` in expression context. | ✓ | ✓ | ✓ |
| O116 | constant_folding | Fold constant `[list a b c]` to literal value. |  | ✓ | ✓ |
| O117 | readability | Simplify `[string length $s] == 0` → `$s eq ""`. | ✓ | ✓ | ✓ |
| O118 | constant_folding | Fold constant `[lindex {a b c} 1]` to element. |  | ✓ | ✓ |
| O119 | pattern | Pack consecutive `set` literals into `lassign`/`foreach`. |  | ✓ | ✓ |
| O120 | readability | Prefer `eq`/`ne` over `==`/`!=` for string comparisons. | ✓ | ✓ | ✓ |
| O121 | recursion | Rewrite self-recursive tail calls to `tailcall`. |  |  | ✓ |
| O122 | recursion | Convert fully tail-recursive proc to iterative `while` loop. |  |  | ✓ |
| O123 | recursion | Detect non-tail recursion eligible for accumulator introduction (hint only). |  |  | ✓ |
| O124 | dce | Comment out unused procs in iRules (not called from any event). |  |  | ✓ |
| O125 | code_motion | Sink side-effect-free assignments into the deepest decision block (`if`/`switch`) that uses them. |  |  | ✓ |
| O126 | dce | Remove unused variable assignments — eliminate `set` statements for variables that are never read. |  |  | ✓ |
| O127 | code_motion | Inline single-use variable assignment — eliminate redundant variable load by folding `set` into the use site. |  |  | ✓ |
| O128 | readability | Rewrite `[expr {[llength $L] - N}]` / `[expr {[string length $s] - N}]` to `end-(N-1)` when used as an index argument. | ✓ | ✓ | ✓ |
| O129 | constant_folding | Fold a pure builtin command substitution with constant arguments (`[string length ...]`, `[join ...]`, `[format ...]`, `[dict get ...]`, …). |  | ✓ | ✓ |
| O130 | pattern | Fold static `lappend` list build chains into a single assignment. |  | ✓ | ✓ |

**Profiles:** `off` disables all passes. `readability`, `standard`, and `full` enable
progressively more passes (single-pass). `aggressive` = `full` with multi-pass
to fixpoint (up to 5 iterations). The default editor profile is `readability`;
explicit actions (CLI, chat, MCP) default to `full`.
