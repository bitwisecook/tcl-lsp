# Residual audit issues

The audit filed 87 issues on 14 December 2026. GitHub had 142 open issues after filing. Each issue links to the evidence for its tracker entries.

Use the saved evidence to establish a current baseline for older observations and benchmark leads.

## Structural

| Issue | Tracker entries | Work |
| --- | --- | --- |
| [#1655](https://github.com/bitwisecook/tcl-lsp/issues/1655) | C246 | Prove bound scripts and return completion before recording Clay factories |
| [#1956](https://github.com/bitwisecook/tcl-lsp/issues/1956) | [Tcllib class navigation](1956/README.md) | Verified complete and closed: #3078 at `c3039519` (46/46 replay on `eb43eccf`) |
| [#2065](https://github.com/bitwisecook/tcl-lsp/issues/2065) | C243, C244 | Verified complete and closed: #3048 at `2ae59130`. Follow-up [#3070](https://github.com/bitwisecook/tcl-lsp/issues/3070) (C250–C252) |
| [#3070](https://github.com/bitwisecook/tcl-lsp/issues/3070) | C250, C251, C252 | Verified complete and closed: #3081 at `67b9a2b7` (50/50). Follow-ups [#3101](https://github.com/bitwisecook/tcl-lsp/issues/3101), [#3097](https://github.com/bitwisecook/tcl-lsp/issues/3097) |
| [#3071](https://github.com/bitwisecook/tcl-lsp/issues/3071) | C253–C257 | TclVM `incr` parity: 8.4 32-bit wrap, 8.6 errorCode, 8.4 wording, literal array-element bytecode |
| [#3073](https://github.com/bitwisecook/tcl-lsp/issues/3073) | C258 | `interp cancel -unwind` of an idle child is not kept in force |
| [#3074](https://github.com/bitwisecook/tcl-lsp/issues/3074) | C259–C263 | Background error report parity in TclVM and the standalone runtime |
| [#3076](https://github.com/bitwisecook/tcl-lsp/issues/3076) | C264 | A failed element lookup must end active array searches |
| [#3077](https://github.com/bitwisecook/tcl-lsp/issues/3077) | C265–C268 | `array` parity: names/get order, 8.4 wording, TclVM 9.x subcommand list, unset trace name via `eval` |
| [#3080](https://github.com/bitwisecook/tcl-lsp/issues/3080) | C269, C270 | Verified complete and closed: #3086 at `7dfa1a15` (100/100; #2307 validator 555/555). Follow-up [#3089](https://github.com/bitwisecook/tcl-lsp/issues/3089) |
| [#3089](https://github.com/bitwisecook/tcl-lsp/issues/3089) | C276 | O109 deletes a store before a write in a short-circuited operand of a plain `expr` command |
| [#3098](https://github.com/bitwisecook/tcl-lsp/issues/3098) | C279 | (2.2.8) W210 false positive after a proc that sets the variable through a computed command or `eval` once a package makes the module opaque (exposed by #3088) |
| [#3099](https://github.com/bitwisecook/tcl-lsp/issues/3099) | C280 | W210 false positive: a computed command call inside a proc does not taint its locals |
| [#3100](https://github.com/bitwisecook/tcl-lsp/issues/3100) | — | W123 and navigation: retirement, rename and import shapes deferred from #3056 |
| [#3101](https://github.com/bitwisecook/tcl-lsp/issues/3101) | — | Realm and rename navigation: import, namespace-delete and instance shapes deferred from #3081 |
| [#3102](https://github.com/bitwisecook/tcl-lsp/issues/3102) | C281 | (2.2.8) W210 false positive on an eager word of an imported tcltest `test` that reads a set variable (new with #3066) |
| [#3103](https://github.com/bitwisecook/tcl-lsp/issues/3103) | C282 | (2.2.8) W210 false positive: a variable set in an earlier tcltest `test` script is unset in a later one (new with #3066) |
| [#3104](https://github.com/bitwisecook/tcl-lsp/issues/3104) | C283 | (2.2.8) W210 false positive: regexp, scan, binary scan and dict for output variables inside tcltest scripts (new with #3066) |
| [#3105](https://github.com/bitwisecook/tcl-lsp/issues/3105) | C284 | (2.2.8) W210 missed: a top-level write after a tcltest `test` hides an undefined read in its script (#3066 regression) |
| [#3106](https://github.com/bitwisecook/tcl-lsp/issues/3106) | C285 | W210 treats a user-defined or unimported `test` command as tcltest (older) |
| [#3109](https://github.com/bitwisecook/tcl-lsp/issues/3109) | C286 | (2.2.8) Navigation lost at a live call to a qualified import that is renamed or deleted later (new with #3056) |
| [#3110](https://github.com/bitwisecook/tcl-lsp/issues/3110) | C287 | (2.2.8) A rename that fails inside catch retires the name in the LSP: false W123 and lost navigation (new with #3056) |
| [#3111](https://github.com/bitwisecook/tcl-lsp/issues/3111) | C288 | Retired-name navigation gaps: class and alias hover, namespace path, rename into a namespace, cross-document (older) |
| [#3114](https://github.com/bitwisecook/tcl-lsp/issues/3114) | C289 | W138 missed: namespace delete, forget or rename inside a body is not applied to imports (new with #3081) |
| [#3115](https://github.com/bitwisecook/tcl-lsp/issues/3115) | C290 | False W138: re-export, imports inside catch/if/proc, namespace path and proc-before-import are not followed (older) |
| [#3116](https://github.com/bitwisecook/tcl-lsp/issues/3116) | C291 | Hover and definition ignore the realm after import deletion and qualified renames (older) |
| [#3117](https://github.com/bitwisecook/tcl-lsp/issues/3117) | C292 | W123 ignores namespace visibility: a proc of the same name in any namespace suppresses it (older) |
| [#3118](https://github.com/bitwisecook/tcl-lsp/issues/3118) | — | W210 false positive when a previous tcltest script binds a variable in a different CFG block (older; follow-up to #3103) |
| [#3121](https://github.com/bitwisecook/tcl-lsp/issues/3121) | C293 | (2.2.8) W210 false positive: array-element index variable in a nested by-name writer (new with #3092) |
| [#3122](https://github.com/bitwisecook/tcl-lsp/issues/3122) | C294 | (2.2.8) W210 false positive: foreach/scan/regexp-bound variable next to a nested writer (new with #3092) |
| [#3123](https://github.com/bitwisecook/tcl-lsp/issues/3123) | C295 | (2.2.8) W210 false positive: channel variable after chan event with a substituted script (new with #3092) |
| [#3124](https://github.com/bitwisecook/tcl-lsp/issues/3124) | C296 | W210: the #3096 same-command alias recovery covers only the exact proc-first shape (older) |
| [#3125](https://github.com/bitwisecook/tcl-lsp/issues/3125) | C297 | W210: rebound builtin setters are not resolved inside procs (older) |
| [#3126](https://github.com/bitwisecook/tcl-lsp/issues/3126) | C298 | W210 false negative: read-before-write missed for some writers and inside expressions (older) |
| [#3131](https://github.com/bitwisecook/tcl-lsp/issues/3131) | C299 | Miscompile: O126 deletes a caller store read through upvar 1 inside apply (older) |
| [#3132](https://github.com/bitwisecook/tcl-lsp/issues/3132) | C300 | Miscompile: O126 deletes a store read by an escaped \[set x\] in a quoted script (older) |
| [#3134](https://github.com/bitwisecook/tcl-lsp/issues/3134) | C301 | Verified complete on `0071107e` after #3197 and the O108 fix-forward #3200 |
| [#3135](https://github.com/bitwisecook/tcl-lsp/issues/3135) | C302 | Issue reports still carry external content: hover text from outside definitions, guessable fingerprints (older) |
| [#3136](https://github.com/bitwisecook/tcl-lsp/issues/3136) | C303 | tcl report --replay fails on unchanged reports with relative or outside-linked library paths (older) |
| [#3138](https://github.com/bitwisecook/tcl-lsp/issues/3138) | C304 | Tcllib virtchannel classes: wrong subcommand, events constructor args and oo::define method arity no longer checked (new with #3127) |
| [#3139](https://github.com/bitwisecook/tcl-lsp/issues/3139) | C305 | Instance methods of registry-modelled TclOO classes are not checked (unknown method, arity) (older) |
| [#3140](https://github.com/bitwisecook/tcl-lsp/issues/3140) | C306 | False E002: tcl::chan::cat with no arguments (older) |
| [#3137](https://github.com/bitwisecook/tcl-lsp/issues/3137) | C307 | ttk theme settings scripts are not highlighted properly (external, georgtree) |
| [#3142](https://github.com/bitwisecook/tcl-lsp/issues/3142) | C308 | W210 false negative: read after a computed-head or eval-args setter call (new with #3112) |
| [#3143](https://github.com/bitwisecook/tcl-lsp/issues/3143) | C309 | W210 false negative: regexp array-element write hides another element read in a test body (new with #3113) |
| [#3144](https://github.com/bitwisecook/tcl-lsp/issues/3144) | C310 | (2.2.8) W210 false positive: test body guarded by a computed constraint (new with #3113) |
| [#3145](https://github.com/bitwisecook/tcl-lsp/issues/3145) | C311 | (2.2.8) W210 false positive on eager words of the second and later test in a block (#3102 partial) |
| [#3146](https://github.com/bitwisecook/tcl-lsp/issues/3146) | C312 | W210: settled LSP reports cross-test reads inside a proc that the CLI clears |
| [#3147](https://github.com/bitwisecook/tcl-lsp/issues/3147) | C313 | W210 false negative: glob-imported tcltest helpers silence later reads in tests (older) |
| [#3148](https://github.com/bitwisecook/tcl-lsp/issues/3148) | C314 | W210 false positive: #3098 setters called inside catch/if/foreach/switch or via apply (older) |
| [#3152](https://github.com/bitwisecook/tcl-lsp/issues/3152) | C315 | W210 false negative: reads next to an array-element by-name writer (lost since #3092/#3130) |
| [#3153](https://github.com/bitwisecook/tcl-lsp/issues/3153) | C316 | (2.2.8) W210 false positive: regexp-bound while variable when the file has interp alias, trace or ensemble create (#3092/#3130) |
| [#3154](https://github.com/bitwisecook/tcl-lsp/issues/3154) | C317 | (2.2.8) W210 false positive: foreach ... break binders after regexp -indices in a while condition (new with #3092) |
| [#3155](https://github.com/bitwisecook/tcl-lsp/issues/3155) | C318 | S100/S102 still fire for non-empty literal, copied and dict accumulators (#940 neighbours) (older) |
| [#3083](https://github.com/bitwisecook/tcl-lsp/issues/3083) | C271 | W210 counts `info exists` as a read when it is nested inside another substitution |
| [#3084](https://github.com/bitwisecook/tcl-lsp/issues/3084) | C272 | (2.2.8) False W210 after a caller-binding `upvar` helper called inside `catch` (#3075 regression) |
| [#3085](https://github.com/bitwisecook/tcl-lsp/issues/3085) | C273, C274 | The optimiser forwards a global past a callee that writes it through a forwarded or computed link name |
| [#3087](https://github.com/bitwisecook/tcl-lsp/issues/3087) | C275 | O125 sinks a store past a write in a nested `if`/`switch` header inside the target arm |
| [#2327](https://github.com/bitwisecook/tcl-lsp/issues/2327) | — | Verified complete and closed: fix-forward #3082 at `c2241595` (825/825). Validation PARTIAL; follow-up [#3087](https://github.com/bitwisecook/tcl-lsp/issues/3087) |
| [#2914](https://github.com/bitwisecook/tcl-lsp/issues/2914) | [Package and import controls](2914/README.md) | Resolve a local procedure installed after a package load or namespace import |
| [#2933](https://github.com/bitwisecook/tcl-lsp/issues/2933) | S1, C34, C46, C60, C61, C62, C143, C146, C157, C158, C167, C168, C212, C228, C231 | Unify release-specific numeric reads |
| [#2934](https://github.com/bitwisecook/tcl-lsp/issues/2934) | S2 | Share release-specific character unit reading |
| [#2935](https://github.com/bitwisecook/tcl-lsp/issues/2935) | S4, C124, C125, C152 | Share variable miss classification across runtimes |
| [#2936](https://github.com/bitwisecook/tcl-lsp/issues/2936) | S6, S25, C121, C142, C172, C173, C174 | Unify registry availability checks and derive registry facts |
| [#2937](https://github.com/bitwisecook/tcl-lsp/issues/2937) | S7 | Represent namespace event guards in the shared runtime API |
| [#2938](https://github.com/bitwisecook/tcl-lsp/issues/2938) | S8, C27, C163, C164 | Centralize parse fault frame end by release |
| [#2939](https://github.com/bitwisecook/tcl-lsp/issues/2939) | S10 | Share stored NUL conversion with the C shim |
| [#2940](https://github.com/bitwisecook/tcl-lsp/issues/2940) | S11, C175 | Complete interpreter profile and pin inheritance |
| [#2941](https://github.com/bitwisecook/tcl-lsp/issues/2941) | S14, C47, C48, C50 | Move element-key classification into tcl-syntax naming |
| [#2942](https://github.com/bitwisecook/tcl-lsp/issues/2942) | S15 | Derive upvar pairing from shared registry roles |
| [#2943](https://github.com/bitwisecook/tcl-lsp/issues/2943) | S19, C8 | Use EagerInvocations for load-time call order |
| [#2944](https://github.com/bitwisecook/tcl-lsp/issues/2944) | S20, S21 | Share loop facts and deferred analyser decisions |
| [#2945](https://github.com/bitwisecook/tcl-lsp/issues/2945) | S23 | Give pack files one shared identity |
| [#2946](https://github.com/bitwisecook/tcl-lsp/issues/2946) | S24, C192 | Fold document stub discovery into DocumentCommandSurface |
| [#2947](https://github.com/bitwisecook/tcl-lsp/issues/2947) | S26, C119, C120 | Carry the execution namespace on BodyUnit |

## Correctness, parity and editor behaviour

| Issue | Tracker entries | Work |
| --- | --- | --- |
| [#973](https://github.com/bitwisecook/tcl-lsp/issues/973) | C245 | Verified complete and closed: #3056 at `eb43eccf` (60/60). Follow-ups [#3100](https://github.com/bitwisecook/tcl-lsp/issues/3100), [#3097](https://github.com/bitwisecook/tcl-lsp/issues/3097) |
| [#1710](https://github.com/bitwisecook/tcl-lsp/issues/1710) | C237, C238, C239 | Verified complete and closed: #3057 merged at `566b5b4cf` |
| [#2952](https://github.com/bitwisecook/tcl-lsp/issues/2952) | C217 | Verified complete and closed: #3047 at `c700a85c` and #3063 at `8fd3a919` |
| [#2953](https://github.com/bitwisecook/tcl-lsp/issues/2953) | C221 | Preserve preceding stores when sourced code changes a command binding |
| [#2954](https://github.com/bitwisecook/tcl-lsp/issues/2954) | C213, C220, C222, C33, C39, C154, C155, C198 | Use ordered variable reads and resolved command roles for W210 |
| [#2955](https://github.com/bitwisecook/tcl-lsp/issues/2955) | C218 | Bind formal parameters in loadable SpecTcl procedure bodies |
| [#2956](https://github.com/bitwisecook/tcl-lsp/issues/2956) | C219 | Resolve qualified TclOO helpers at their actual call site |
| [#2957](https://github.com/bitwisecook/tcl-lsp/issues/2957) | pack hover | Provide command hover for packs with no authored hover block |
| [#2959](https://github.com/bitwisecook/tcl-lsp/issues/2959) | C16, C9, C15 | Preserve ordered variable reads in both tcltest command spellings |
| [#2960](https://github.com/bitwisecook/tcl-lsp/issues/2960) | C10 | Verified complete and closed: #3075 merged at `d8f42ef3` |
| [#2992](https://github.com/bitwisecook/tcl-lsp/issues/2992) | C6, C202, C203, C209, C210, C242 | Resolve ensemble subcommands across files and load order |
| [#2993](https://github.com/bitwisecook/tcl-lsp/issues/2993) | C7, C201 | Identify the actual TclOO configure override in property diagnostics |
| [#2994](https://github.com/bitwisecook/tcl-lsp/issues/2994) | C11, C32, C40, C137, C197, C200, C240 | Unify TclOO receiver and target facts for editor navigation |
| [#2995](https://github.com/bitwisecook/tcl-lsp/issues/2995) | C17, C189 | Verified complete and closed: #3052 merged at `80e36c3f8` and the clean merged replay passed. [Replay](https://github.com/bitwisecook/tcl-lsp/issues/2995#issuecomment-7776043607) |
| [#2996](https://github.com/bitwisecook/tcl-lsp/issues/2996) | C23, C135, C136, C176 | Keep bare and braced variable scanning consistent across parser consumers |
| [#2997](https://github.com/bitwisecook/tcl-lsp/issues/2997) | C28, C94, C183, C205, C207 | Complete runtime encoding names, source text and channel input parity |
| [#2998](https://github.com/bitwisecook/tcl-lsp/issues/2998) | C29, C30 | Recheck the remaining upstream TclVM suite failures by release |
| [#2999](https://github.com/bitwisecook/tcl-lsp/issues/2999) | C35, C156 | Complete release-sensitive binary format behaviour, including scalar fields and float packing |
| [#3000](https://github.com/bitwisecook/tcl-lsp/issues/3000) | C36, C56, C57, C66, C67, C165 | Match string command value representation across Tcl releases |
| [#3001](https://github.com/bitwisecook/tcl-lsp/issues/3001) | C38, C41, C51, C52, C74 | Preserve frame-sensitive and ordered effects in optimiser substitutions |
| [#3002](https://github.com/bitwisecook/tcl-lsp/issues/3002) | C44, C79, C80, C81, C84, C118 | Match package command version, ordering and error parity |
| [#3003](https://github.com/bitwisecook/tcl-lsp/issues/3003) | C53, C153, C162 | Use release-aware collection command results in constant folding |
| [#3004](https://github.com/bitwisecook/tcl-lsp/issues/3004) | C54, C159 | Match substitution completion and expression result semantics in the runtimes |
| [#3005](https://github.com/bitwisecook/tcl-lsp/issues/3005) | C69, C70, C71, C72, C103, C123 | Match interpreter namespace and coroutine publication order |
| [#3006](https://github.com/bitwisecook/tcl-lsp/issues/3006) | C73, C100 | Keep diagnostic settling and pending-write analysis observable in the editor |
| [#3007](https://github.com/bitwisecook/tcl-lsp/issues/3007) | C77, C204 | Propagate resolved command identity into nested editor dispatch |
| [#3008](https://github.com/bitwisecook/tcl-lsp/issues/3008) | C95, C96, C97, C104, C105, C106, C107, C108, C122, C171, C230 | Match runtime script and frame introspection and error metadata |
| [#3010](https://github.com/bitwisecook/tcl-lsp/issues/3010) | C141, C149, C179 | Preserve native iRules expression and cross-event call semantics |
| [#3011](https://github.com/bitwisecook/tcl-lsp/issues/3011) | C144, C145 | Recheck runtime numeric and list value conversions in Tcl commands |
| [#3012](https://github.com/bitwisecook/tcl-lsp/issues/3012) | C148 | Derive Tcltest namespace exports from the shipped package surface |
| [#3014](https://github.com/bitwisecook/tcl-lsp/issues/3014) | C160, C208 | Respect profile-specific builtin availability in folds and bytecode |
| [#3015](https://github.com/bitwisecook/tcl-lsp/issues/3015) | C161 | Make cross-version Tcl runtime oracle tests locale-independent |
| [#3016](https://github.com/bitwisecook/tcl-lsp/issues/3016) | C182 | Use the Tcl release's regexp hex escape grammar |
| [#3017](https://github.com/bitwisecook/tcl-lsp/issues/3017) | C193, C194 | Make namespace-variable rename consistent before and after workspace indexing |
| [#3018](https://github.com/bitwisecook/tcl-lsp/issues/3018) | C196 | Require whole-unit call evidence for native integer parameter proofs |
| [#3019](https://github.com/bitwisecook/tcl-lsp/issues/3019) | C93, C99 | Preserve subcommand completion in nested executable and array-index positions |
| [#3026](https://github.com/bitwisecook/tcl-lsp/issues/3026) | C233, C236 | Verified complete and closed: #3068 merged at `d457b2d0` |
| [#3027](https://github.com/bitwisecook/tcl-lsp/issues/3027) | C234 | Verified complete and closed: #3050 merged at `c9321c73` |
| [#3029](https://github.com/bitwisecook/tcl-lsp/issues/3029) | C235 | Verified complete and closed: #3054 merged at `5fef6418a` |
| [#3039](https://github.com/bitwisecook/tcl-lsp/issues/3039) | [Tcllib package providers](3039/README.md) | Verified complete and closed: #3055 merged at `df34b7b46` |
| [#3040](https://github.com/bitwisecook/tcl-lsp/issues/3040) | C241 | Verified complete and closed after #3069 merged at `a38f84a5e`. Ordinary user-ensemble usage and compiler precision remain tracked under #3005. |

## Performance and tooling

| Issue | Tracker entries | Work |
| --- | --- | --- |
| [#2948](https://github.com/bitwisecook/tcl-lsp/issues/2948) | P21 | Avoid materialising all character units for one string index read |
| [#2949](https://github.com/bitwisecook/tcl-lsp/issues/2949) | P22 | Make Tcl string first and last scale on repeated prefixes |
| [#2950](https://github.com/bitwisecook/tcl-lsp/issues/2950) | P29, P30 | Reuse strict parse boundaries during command-at-a-time compilation |
| [#2951](https://github.com/bitwisecook/tcl-lsp/issues/2951) | P58 | Reuse a line index when advancing standalone source frames |
| [#2961](https://github.com/bitwisecook/tcl-lsp/issues/2961) | P1, P5, P10, P14 | Measure and reduce repeated work in multi-file CLI diagnostics |
| [#2962](https://github.com/bitwisecook/tcl-lsp/issues/2962) | P4, P17 | Use indexed SSA definitions for diagnostic queries |
| [#2963](https://github.com/bitwisecook/tcl-lsp/issues/2963) | P6, P18 | Reuse positioned variable and existence facts within one diagnostic statement |
| [#2964](https://github.com/bitwisecook/tcl-lsp/issues/2964) | P7 | Avoid rebuilding export-derived ensemble tables after each proc declaration |
| [#2965](https://github.com/bitwisecook/tcl-lsp/issues/2965) | P9 | Reuse inherited property sets across configure diagnostics |
| [#2966](https://github.com/bitwisecook/tcl-lsp/issues/2966) | P12, P68 | Reuse analysed TclOO callback and method reference sites |
| [#2967](https://github.com/bitwisecook/tcl-lsp/issues/2967) | P13 | Index object-method code lens targets once per request |
| [#2968](https://github.com/bitwisecook/tcl-lsp/issues/2968) | P15, P52 | Reuse command syntax and registry snapshots across code actions |
| [#2969](https://github.com/bitwisecook/tcl-lsp/issues/2969) | P16, P23, P24, P27 | Remove repeated whole-unit work in minifier name compaction |
| [#2970](https://github.com/bitwisecook/tcl-lsp/issues/2970) | P19 | Skip self-call scans when O122 has no tail candidate |
| [#2971](https://github.com/bitwisecook/tcl-lsp/issues/2971) | P25 | Reuse compilation-unit memo keys in editor checks |
| [#2972](https://github.com/bitwisecook/tcl-lsp/issues/2972) | P28, P40 | Measure focused report latency with large workspace roots |
| [#2973](https://github.com/bitwisecook/tcl-lsp/issues/2973) | P32, P41 | Reuse regexp scan plans and shared release-unit projections |
| [#2974](https://github.com/bitwisecook/tcl-lsp/issues/2974) | P33, P49 | Index package candidates and reuse parsed requirements |
| [#2975](https://github.com/bitwisecook/tcl-lsp/issues/2975) | P34, P60 | Reuse registry argument roles across script timing and variable analysis |
| [#2976](https://github.com/bitwisecook/tcl-lsp/issues/2976) | P35, P36 | Reduce duplicate parsing and compilation in Cargo smoke selection |
| [#2977](https://github.com/bitwisecook/tcl-lsp/issues/2977) | P37 | Drain differential backend output before waiting for child exit |
| [#2978](https://github.com/bitwisecook/tcl-lsp/issues/2978) | P38 | Profile source compilation during SCF load |
| [#2979](https://github.com/bitwisecook/tcl-lsp/issues/2979) | P39, C59 | Reuse positioned decomposition for nested template array indices |
| [#2980](https://github.com/bitwisecook/tcl-lsp/issues/2980) | P45 | Avoid repeated ancestor-prefix work in fresh VM namespaces |
| [#2981](https://github.com/bitwisecook/tcl-lsp/issues/2981) | P46 | Avoid collecting variable spans for command-only expression queries |
| [#2982](https://github.com/bitwisecook/tcl-lsp/issues/2982) | P47, P48, P54 | Reuse line indexes and normalized text across document snapshots |
| [#2983](https://github.com/bitwisecook/tcl-lsp/issues/2983) | P50 | Avoid cooking every channel-write argument for arity checks |
| [#2985](https://github.com/bitwisecook/tcl-lsp/issues/2985) | P53 | Measure and consolidate shared source-decoder scans |
| [#2986](https://github.com/bitwisecook/tcl-lsp/issues/2986) | P55, P56, P59 | Measure cold and warm completion syntax capture |
| [#2987](https://github.com/bitwisecook/tcl-lsp/issues/2987) | P61 | Index registry wildcard imports for scoped highlighting |
| [#2988](https://github.com/bitwisecook/tcl-lsp/issues/2988) | P62 | Use dense block IDs throughout BPF cycle detection |
| [#2989](https://github.com/bitwisecook/tcl-lsp/issues/2989) | P63 | Reuse branch and join facts during bytecode return emission |
| [#2990](https://github.com/bitwisecook/tcl-lsp/issues/2990) | P64, C109, C110, C111, C112, C113, C114 | Use retained word parts for interpolation escape checks |
| [#2991](https://github.com/bitwisecook/tcl-lsp/issues/2991) | P67 | Explain diagnostic build differences after workspace test runs |

## External packaging request

| Issue | Finding | Scope |
| --- | --- | --- |
| [#3203](https://github.com/bitwisecook/tcl-lsp/issues/3203) | — | Nix packaging request. No duplicate found in open and closed issues. Unassigned and outside the 2.2.8 release scope. |

## Existing GitHub issues

| GitHub | Tracker entries |
| --- | --- |
| [#2177](https://github.com/bitwisecook/tcl-lsp/issues/2177) | C22, C58, C63, C64 (verified complete and closed via #3049) |
| [#2189](https://github.com/bitwisecook/tcl-lsp/issues/2189) | C82, C83, C87 |
| [#2263](https://github.com/bitwisecook/tcl-lsp/issues/2263) | C42 (verified complete and closed via #3058; residual: no W210 after a nested unset of a bound variable) |
| [#2290](https://github.com/bitwisecook/tcl-lsp/issues/2290) | C5 |
| [#2307](https://github.com/bitwisecook/tcl-lsp/issues/2307) | C49 (verified complete and closed via #3072) |
| [#2543](https://github.com/bitwisecook/tcl-lsp/issues/2543) | P3 |
| [#2545](https://github.com/bitwisecook/tcl-lsp/issues/2545) | C24, C25, C181, C184, C185 |
| [#2546](https://github.com/bitwisecook/tcl-lsp/issues/2546) | P20 |
| [#2658](https://github.com/bitwisecook/tcl-lsp/issues/2658) | C3 |
| [#2823](https://github.com/bitwisecook/tcl-lsp/issues/2823) | C178 |
| [#2911](https://github.com/bitwisecook/tcl-lsp/issues/2911) | C223, C225 (C186, C227 and C229 verified complete via #2927) |

## Earlier fixes recorded in the audit

| GitHub | Tracker entries |
| --- | --- |
| [PR #2813](https://github.com/bitwisecook/tcl-lsp/pull/2813) | C55 |
| [PR #2821](https://github.com/bitwisecook/tcl-lsp/pull/2821) | C170 |
| [PR #2830](https://github.com/bitwisecook/tcl-lsp/pull/2830) | C139, C191 |
| [PR #2843](https://github.com/bitwisecook/tcl-lsp/pull/2843) | C206 |
| [PR #2850](https://github.com/bitwisecook/tcl-lsp/pull/2850) | C147 |
| [PR #2864](https://github.com/bitwisecook/tcl-lsp/pull/2864) | C43 |
| [PR #2866](https://github.com/bitwisecook/tcl-lsp/pull/2866) | C18, C19 |
| [PR #2883](https://github.com/bitwisecook/tcl-lsp/pull/2883) | C195 |
| [PR #2889](https://github.com/bitwisecook/tcl-lsp/pull/2889) | C140, C180 |

## Independent closeout follow-up

- [#3222](https://github.com/bitwisecook/tcl-lsp/issues/3222) (2.2.8 verified complete at `3d8c5262f`): O100 replaces a variable increment operand with a literal on Tcl 9 and changes the result. C231 result forwarding is verified on merged `6c75172b9`; C167 still tracks native dispatch parity in #2933. [Separate operand witness](2933/chunk-04/c231/README.md)

- [#3221](https://github.com/bitwisecook/tcl-lsp/issues/3221) (unmarked, unassigned): W220 reports an observed namespace write as unread on fresh `fdeecbe762` CLI and settled LSP. The focused #3134 optimiser replay passed 30/30. Recheck the diagnostic on current `rust`. [Independent results](release-2.2.8/validation/chunk-03-closeout/steward-3134-replay.json)

<!-- generated: issues from #3228 on (steward, board/resid.py) -->

## Issues from #3228 on

436 issues, 45 of them open. The closing comment of an issue names its replay. An open issue shows the chunk that has it on the whiteboard.

| Issue | State | Chunk | Title |
| --- | --- | --- | --- |
| [#3228](https://github.com/bitwisecook/tcl-lsp/issues/3228) | Closed, completed 2026-12-30 | — | W210 false positive: a variable set by an `upvar` helper whose other path raises an error |
| [#3229](https://github.com/bitwisecook/tcl-lsp/issues/3229) | Closed, completed 2026-12-22 | — | Miscompile: O102 forwarding into a renamed or computed `incr` changes overflow behaviour |
| [#3230](https://github.com/bitwisecook/tcl-lsp/issues/3230) | Closed, completed 2026-12-22 | — | Miscompile: O102 forwards a stale value past a renamed `incr` nested in a command substitution |
| [#3231](https://github.com/bitwisecook/tcl-lsp/issues/3231) | Open | 18 | f5-query: fetch and push over iControl REST fail with "mutation is disabled" (worked in v2.2.7) |
| [#3235](https://github.com/bitwisecook/tcl-lsp/issues/3235) | Closed, completed 2026-12-23 | — | Miscompile: O125 sinks a store past a later `[incr n]` in a `while` condition, a `set` value or a `catch` body |
| [#3236](https://github.com/bitwisecook/tcl-lsp/issues/3236) | Closed, completed 2026-12-23 | — | Miscompile: a renamed `set`, `scan` or `regexp` in a command substitution is not seen as writing its variable |
| [#3237](https://github.com/bitwisecook/tcl-lsp/issues/3237) | Closed, completed 2026-12-23 | — | Miscompile: O109 deletes the store before a direct call that reaches `incr` through two renames or a later alias |
| [#3238](https://github.com/bitwisecook/tcl-lsp/issues/3238) | Closed, completed 2026-12-23 | — | Miscompile: O126 deletes the store read by a renamed `incr` whose variable name is computed |
| [#3239](https://github.com/bitwisecook/tcl-lsp/issues/3239) | Closed, completed 2026-12-23 | — | Miscompile: `rename incr` onto another builtin's name keeps that builtin's variable roles |
| [#3240](https://github.com/bitwisecook/tcl-lsp/issues/3240) | Closed, completed 2026-12-24 | — | Miscompile: O119 packs `set` statements into `foreach` and changes `incr` overflow on Tcl 8.4 |
| [#3244](https://github.com/bitwisecook/tcl-lsp/issues/3244) | Closed, completed 2026-12-23 | — | O109 deletes a store a switch arm reads by name when another read is $name |
| [#3247](https://github.com/bitwisecook/tcl-lsp/issues/3247) | Closed, completed 2026-12-30 | — | Runtimes: stdin mode runs a command early when a bracketed {*}{…} list spans lines |
| [#3248](https://github.com/bitwisecook/tcl-lsp/issues/3248) | Closed, completed 2026-12-25 | — | Rename of a procedure, class or method edits the wrong text in a just-edited file and misses files not scanned yet |
| [#3249](https://github.com/bitwisecook/tcl-lsp/issues/3249) | Closed, completed 2026-12-23 | — | W210 false positive: `set ::x` before or in a tcltest body does not count for a later `$x` |
| [#3250](https://github.com/bitwisecook/tcl-lsp/issues/3250) | Closed, completed 2026-12-30 | — | W210 false negative: a constraint that names a variable but does not depend on it hides the read |
| [#3251](https://github.com/bitwisecook/tcl-lsp/issues/3251) | Closed, completed 2026-12-30 | — | W210 false negative: some later `testConstraint` calls are not seen to replace an earlier one |
| [#3252](https://github.com/bitwisecook/tcl-lsp/issues/3252) | Closed, completed 2026-12-30 | — | W210 false negative: a quoted `"unset"` or `"::tcltest::testConstraint"` silences later tests |
| [#3253](https://github.com/bitwisecook/tcl-lsp/issues/3253) | Closed, completed 2026-12-30 | — | W210 false negative: `namespace eval` and an earlier `[info exists x]` together silence a later test |
| [#3254](https://github.com/bitwisecook/tcl-lsp/issues/3254) | Closed, completed 2026-12-24 | — | W210 false positive: `set` with a backslash-escaped variable name does not count as setting it |
| [#3255](https://github.com/bitwisecook/tcl-lsp/issues/3255) | Closed, completed 2026-12-24 | — | Registry: exact completion counts `switch --` and other options as arguments, so a valid call reads as an error |
| [#3256](https://github.com/bitwisecook/tcl-lsp/issues/3256) | Closed, completed 2026-12-24 | — | O109 deletes a store whose reads stay when O100 and O102 are disabled |
| [#3257](https://github.com/bitwisecook/tcl-lsp/issues/3257) | Closed, completed 2026-12-30 | — | TclVM: `yield` through an interp alias fails with "cannot yield: C stack busy" |
| [#3258](https://github.com/bitwisecook/tcl-lsp/issues/3258) | Closed, completed 2026-12-30 | — | `array names` rejects the `-exact`, `-glob` and `-regexp` modes in both runtimes |
| [#3259](https://github.com/bitwisecook/tcl-lsp/issues/3259) | Closed, completed 2026-12-30 | — | Runtimes: argument-count errors ignore renamed, qualified and aliased command names |
| [#3260](https://github.com/bitwisecook/tcl-lsp/issues/3260) | Closed, completed 2026-12-30 | — | Runtimes: `array`, `string`, `info` and `namespace` are not reported as ensembles |
| [#3261](https://github.com/bitwisecook/tcl-lsp/issues/3261) | Closed, completed 2026-12-30 | — | Standalone runtime: a member command from a later release blocks the global `set` and `unset` |
| [#3262](https://github.com/bitwisecook/tcl-lsp/issues/3262) | Closed, completed 2026-12-25 | — | O129 folds a builtin that `coroutine NAME` or `interp create NAME` has replaced |
| [#3263](https://github.com/bitwisecook/tcl-lsp/issues/3263) | Closed, completed 2026-12-25 | — | Rename and Find References miss code inside a SpecTcl pack command's Body argument |
| [#3264](https://github.com/bitwisecook/tcl-lsp/issues/3264) | Closed, completed 2026-12-25 | — | Rename from a caller breaks a file sourced into two namespaces |
| [#3265](https://github.com/bitwisecook/tcl-lsp/issues/3265) | Closed, completed 2026-12-30 | — | W210 false positive: a tcltest body reads a variable written through `upvar 0` or `upvar #0` |
| [#3266](https://github.com/bitwisecook/tcl-lsp/issues/3266) | Closed, completed 2026-12-30 | — | W210 false positive: a tcltest body in a loop reads what the same body set on an earlier pass |
| [#3267](https://github.com/bitwisecook/tcl-lsp/issues/3267) | Closed, completed 2026-12-30 | — | TclVM substitutes `${name}` in text whose `$` and braces were escaped |
| [#3268](https://github.com/bitwisecook/tcl-lsp/issues/3268) | Closed, completed 2026-12-30 | — | Both runtimes report `missing close-bracket` where Tcl reports `extra characters after close-brace` |
| [#3270](https://github.com/bitwisecook/tcl-lsp/issues/3270) | Closed, completed 2026-12-30 | — | W210 false negative: an `upvar` helper that writes a literal silences reads of names it was not given |
| [#3271](https://github.com/bitwisecook/tcl-lsp/issues/3271) | Closed, completed 2026-12-29 | — | Miscompile: a write in the body or template of a nested builtin (`[if 1 {set n 5}]`, `[subst {[incr n]}]`) is not seen |
| [#3272](https://github.com/bitwisecook/tcl-lsp/issues/3272) | Closed, completed 2026-12-30 | — | Miscompile: a computed variable name in `[unset $v]`, `expr "\$$v"` or a `foreach $v` loop variable does not keep the store it reaches |
| [#3273](https://github.com/bitwisecook/tcl-lsp/issues/3273) | Closed, completed 2026-12-24 | — | Miscompile: O102 forwards the literal of a `set` that no longer runs the builtin |
| [#3274](https://github.com/bitwisecook/tcl-lsp/issues/3274) | Closed, completed 2026-12-30 | — | False W210: `info exists` under another name counts as a read before set (`rename info add; add exists x`) |
| [#3275](https://github.com/bitwisecook/tcl-lsp/issues/3275) | Closed, completed 2026-12-30 | — | W210 false positive: a variable set in a `try ... on ok` handler |
| [#3276](https://github.com/bitwisecook/tcl-lsp/issues/3276) | Closed, completed 2026-12-30 | — | TclVM 8.5/8.6: `missing close-brace` for a multi-line bracket with a non-ASCII quoted word |
| [#3278](https://github.com/bitwisecook/tcl-lsp/issues/3278) | Closed, completed 2026-12-25 | — | Completion offers nothing in quoted words and bracketed namespace eval bodies |
| [#3279](https://github.com/bitwisecook/tcl-lsp/issues/3279) | Closed, completed 2026-12-30 | — | W210 false negative: a helper after nested loops that return, inside `catch` |
| [#3280](https://github.com/bitwisecook/tcl-lsp/issues/3280) | Closed, completed 2026-12-30 | — | W210 inside `catch`: a `for` init that returns, and `finally` after a handler that returns |
| [#3281](https://github.com/bitwisecook/tcl-lsp/issues/3281) | Closed, completed 2026-12-23 | — | Miscompile: O109 deletes the store a command reads when it writes the same variable (`regsub b $n X n`, `lassign $n n`) |
| [#3282](https://github.com/bitwisecook/tcl-lsp/issues/3282) | Closed, completed 2026-12-25 | — | Miscompile: the last alias declared for a name decides every call through it (O100 folds a stale constant) |
| [#3283](https://github.com/bitwisecook/tcl-lsp/issues/3283) | Closed, completed 2026-12-30 | — | Miscompile: a renamed or aliased `upvar`, `variable`, `break` or `continue` is not treated as the builtin |
| [#3284](https://github.com/bitwisecook/tcl-lsp/issues/3284) | Closed, completed 2026-12-30 | — | Lost W210 when a rebound `regexp` does not match, a rebound `unset` removes the variable, or the rename is conditional |
| [#3287](https://github.com/bitwisecook/tcl-lsp/issues/3287) | Closed, completed 2026-12-23 | — | Miscompile: a global a procedure writes through `apply`, `lsort -command`, `coroutine` or a callback is folded |
| [#3288](https://github.com/bitwisecook/tcl-lsp/issues/3288) | Closed, completed 2026-12-30 | — | W210 false negative: a tcltest body reads a variable an earlier test unset, when top-level code set it first |
| [#3289](https://github.com/bitwisecook/tcl-lsp/issues/3289) | Closed, completed 2026-12-24 | — | Miscompile: O102 writes a forwarded literal at the wrong offset for a read inside a carried script |
| [#3290](https://github.com/bitwisecook/tcl-lsp/issues/3290) | Closed, completed 2026-12-30 | — | W210 false positive: a tcltest body loses an `info exists` guard on an element, or one joined with && or \|\| |
| [#3291](https://github.com/bitwisecook/tcl-lsp/issues/3291) | Closed, completed 2026-12-30 | — | W210 false negative: a tcltest loop condition that reads `$:::x` |
| [#3293](https://github.com/bitwisecook/tcl-lsp/issues/3293) | Closed, completed 2026-12-25 | — | Miscompile: O126 deletes a local that a callee reads through `upvar` by a computed name or from a command prefix |
| [#3294](https://github.com/bitwisecook/tcl-lsp/issues/3294) | Closed, completed 2026-12-25 | — | Miscompile: a constant is forwarded past a write trace a helper installs with `uplevel #0 [list trace …]` |
| [#3295](https://github.com/bitwisecook/tcl-lsp/issues/3295) | Closed, completed 2026-12-24 | — | tcl opt forwards a stale value past a command substitution in an array index |
| [#3296](https://github.com/bitwisecook/tcl-lsp/issues/3296) | Closed, completed 2026-12-30 | — | Miscompile: a store read only by the text of an unbraced `expr $s` is deleted |
| [#3297](https://github.com/bitwisecook/tcl-lsp/issues/3297) | Closed, completed 2026-12-30 | — | Miscompile: a store read by `upvar 2` in a procedure called from an `apply` body is deleted |
| [#3301](https://github.com/bitwisecook/tcl-lsp/issues/3301) | Closed, completed 2026-12-23 | — | Miscompile: `(a ? b : c) ? d : e` loses its parentheses in `tcl opt` and `tcl minify` |
| [#3302](https://github.com/bitwisecook/tcl-lsp/issues/3302) | Closed, completed 2026-12-24 | — | Miscompile: O122 turns recursion into a loop that keeps the previous call's locals |
| [#3303](https://github.com/bitwisecook/tcl-lsp/issues/3303) | Closed, completed 2026-12-23 | — | Miscompile: O115 unwraps `[expr {A}] - [expr {B}]` as if it were one `[expr {…}]` |
| [#3304](https://github.com/bitwisecook/tcl-lsp/issues/3304) | Closed, completed 2026-12-23 | — | Miscompile: O101 folds a string `expr` into a command argument without quoting it |
| [#3305](https://github.com/bitwisecook/tcl-lsp/issues/3305) | Closed, completed 2026-12-24 | — | Miscompile: `foreach l $c {…}` with a one-element constant list is replaced by the list value |
| [#3306](https://github.com/bitwisecook/tcl-lsp/issues/3306) | Closed, completed 2026-12-23 | — | Miscompile: O100 forwards a braced list into `foreach` as a quoted word, so its `$` and `[…]` run |
| [#3307](https://github.com/bitwisecook/tcl-lsp/issues/3307) | Closed, completed 2026-12-23 | — | Miscompile: O100 puts an unbalanced brace inside a braced procedure body |
| [#3308](https://github.com/bitwisecook/tcl-lsp/issues/3308) | Closed, completed 2026-12-24 | — | Miscompile: removing the last command of a procedure changes its return value |
| [#3309](https://github.com/bitwisecook/tcl-lsp/issues/3309) | Closed, completed 2026-12-23 | — | Miscompile: O104 drops leading and trailing whitespace when it folds `append l "$x "` |
| [#3310](https://github.com/bitwisecook/tcl-lsp/issues/3310) | Closed, completed 2026-12-24 | — | Miscompile: O108 deletes a constant but keeps the later command that reads it |
| [#3311](https://github.com/bitwisecook/tcl-lsp/issues/3311) | Closed, completed 2026-12-24 | — | Miscompile: O109 empties the init of a `for` whose body always leaves the loop |
| [#3312](https://github.com/bitwisecook/tcl-lsp/issues/3312) | Closed, completed 2026-12-24 | — | Miscompile: O107 deletes an unbraced `break` or `continue` body and leaves `if {0}` with no body |
| [#3313](https://github.com/bitwisecook/tcl-lsp/issues/3313) | Closed, completed 2026-12-29 | — | Miscompile: code inside `[catch {…}]` in a condition or word is not seen as reading or maybe-writing a variable |
| [#3314](https://github.com/bitwisecook/tcl-lsp/issues/3314) | Closed, completed 2026-12-24 | — | Miscompile: O109 deletes a store before `foreach` over an empty list |
| [#3315](https://github.com/bitwisecook/tcl-lsp/issues/3315) | Closed, completed 2026-12-23 | — | TclVM miscompile: `append`, `lappend`, `lset` and `dict set` run brackets and keep backslashes in literal words |
| [#3316](https://github.com/bitwisecook/tcl-lsp/issues/3316) | Closed, completed 2026-12-24 | — | TclVM miscompile: `catch {break}` and `catch {continue}` in a loop leave the loop |
| [#3317](https://github.com/bitwisecook/tcl-lsp/issues/3317) | Closed, completed 2026-12-24 | — | TclVM miscompile: `[catch {return $x} e]` stores the text `$x` |
| [#3318](https://github.com/bitwisecook/tcl-lsp/issues/3318) | Closed, completed 2026-12-23 | — | TclVM 8.4 miscompile: `\|\|`, `&&` and `?:` inside a math function evaluate the operand they should skip |
| [#3319](https://github.com/bitwisecook/tcl-lsp/issues/3319) | Closed, completed 2026-12-23 | — | TclVM 8.4 miscompile: a procedure loses the result of a `switch` that ends it |
| [#3320](https://github.com/bitwisecook/tcl-lsp/issues/3320) | Closed, completed 2026-12-23 | — | TclVM: errorInfo loses the message when `switch` in a `foreach` reads an unset variable |
| [#3321](https://github.com/bitwisecook/tcl-lsp/issues/3321) | Closed, completed 2026-12-30 | — | Tcl 8.4: both runtimes quote `#a` as a list element where Tcl 8.4 does not |
| [#3322](https://github.com/bitwisecook/tcl-lsp/issues/3322) | Closed, completed 2026-12-30 | — | Standalone runtime: `catch {tailcall …}` does not replace the procedure |
| [#3323](https://github.com/bitwisecook/tcl-lsp/issues/3323) | Closed, completed 2026-12-30 | — | Both runtimes: `010 ** 1` is converted, but Tcl returns the operand unchanged |
| [#3324](https://github.com/bitwisecook/tcl-lsp/issues/3324) | Closed, completed 2026-12-24 | — | Miscompile: `tcl minify --aggressive` shortens options and methods that Tcl only accepts in full |
| [#3325](https://github.com/bitwisecook/tcl-lsp/issues/3325) | Closed, completed 2026-12-24 | — | Miscompile: `tcl minify --compact` renames a local that is still used by its old name |
| [#3326](https://github.com/bitwisecook/tcl-lsp/issues/3326) | Closed, completed 2026-12-24 | — | Miscompile: `tcl minify --compact --dialect jim` renames the variables of `dict with` |
| [#3327](https://github.com/bitwisecook/tcl-lsp/issues/3327) | Closed, completed 2026-12-29 | — | `tcl minify` turns an invalid script into one that runs or fails differently |
| [#3328](https://github.com/bitwisecook/tcl-lsp/issues/3328) | Closed, completed 2026-12-24 | — | Miscompile: O119 loses the value of a script that ends in packed `set` statements (2.2.8) |
| [#3330](https://github.com/bitwisecook/tcl-lsp/issues/3330) | Closed, completed 2026-12-24 | — | `tcl minify --aggressive` puts alias variables in data, escaped strings, other interpreters and `global` |
| [#3331](https://github.com/bitwisecook/tcl-lsp/issues/3331) | Closed, completed 2026-12-24 | — | TclVM miscompile: `dict with` and `dict update` lose the write-back when the body stops early |
| [#3332](https://github.com/bitwisecook/tcl-lsp/issues/3332) | Closed, completed 2026-12-24 | — | A `$` before a `"` inside a word (`x"$"`) swallows the following text |
| [#3333](https://github.com/bitwisecook/tcl-lsp/issues/3333) | Closed, duplicate 2026-12-23 | — | Miscompile: a rewrite inside `eval [list …]` edits the start of the file |
| [#3334](https://github.com/bitwisecook/tcl-lsp/issues/3334) | Closed, completed 2026-12-24 | — | Miscompile: O112 lets a comment swallow the next command and re-indents strings |
| [#3335](https://github.com/bitwisecook/tcl-lsp/issues/3335) | Closed, completed 2026-12-24 | — | Miscompile: O109 deletes a global store that is read only inside a `namespace eval` body |
| [#3336](https://github.com/bitwisecook/tcl-lsp/issues/3336) | Closed, completed 2026-12-23 | — | Miscompile: O100 forwards a quoted `foreach` list that opens on a brace as literal text |
| [#3337](https://github.com/bitwisecook/tcl-lsp/issues/3337) | Closed, completed 2026-12-24 | — | Miscompile and false W220: a variable read in the array index of a `return` value is not counted as read |
| [#3338](https://github.com/bitwisecook/tcl-lsp/issues/3338) | Closed, completed 2026-12-30 | — | Miscompile: O125 sinks a `set` past an unbraced `if $cond` that reads it |
| [#3339](https://github.com/bitwisecook/tcl-lsp/issues/3339) | Closed, completed 2026-12-24 | — | Miscompile: O112 unwraps a `switch` whose quoted clause list holds an escaped `$` |
| [#3340](https://github.com/bitwisecook/tcl-lsp/issues/3340) | Closed, completed 2026-12-25 | — | Miscompile: an unbraced elseif condition is treated as if it ran only when reached |
| [#3341](https://github.com/bitwisecook/tcl-lsp/issues/3341) | Closed, duplicate 2026-12-24 | — | Miscompile: foreach with a computed variable name does not invalidate that variable |
| [#3343](https://github.com/bitwisecook/tcl-lsp/issues/3343) | Closed, completed 2026-12-30 | — | Miscompile: a variable a nested command binds itself (`[foreach n …]`, `[try … on error {m} …]`, `[dict with d …]`) is not seen as written |
| [#3344](https://github.com/bitwisecook/tcl-lsp/issues/3344) | Closed, completed 2026-12-30 | — | Miscompile: a nested script the substitution walk cannot locate is taken to write nothing (`[if {*}{1 {incr n}}]`, `[subst $o {[incr n]}]`) |
| [#3345](https://github.com/bitwisecook/tcl-lsp/issues/3345) | Closed, completed 2026-12-30 | — | Miscompile: a write in the text of an unbraced expression (`expr $c`, `if $c`, `[while $c {}]` with `c` = `[incr n] < 3`) is not seen |
| [#3346](https://github.com/bitwisecook/tcl-lsp/issues/3346) | Closed, completed 2026-12-30 | — | Miscompile: `global` or `upvar` in the body of a nested command does not link the variable (`[if 1 {global g}]`) |
| [#3347](https://github.com/bitwisecook/tcl-lsp/issues/3347) | Closed, completed 2026-12-30 | — | Miscompile: a write through a procedure or another frame from inside a nested command is not seen (`[eval {setn}]`, `[uplevel #0 {…}]`, `[apply …]`) |
| [#3348](https://github.com/bitwisecook/tcl-lsp/issues/3348) | Closed, completed 2026-12-24 | — | Wording: rewriting % and ** in an expression changes the error text for a bad operand |
| [#3349](https://github.com/bitwisecook/tcl-lsp/issues/3349) | Closed, completed 2026-12-24 | — | Miscompile: a top-level alias of a global through ::g or #0 is not linked to g (O100, O109) |
| [#3350](https://github.com/bitwisecook/tcl-lsp/issues/3350) | Closed, completed 2026-12-24 | — | Miscompile: O112 deletes a `switch` on an array element with a computed index |
| [#3351](https://github.com/bitwisecook/tcl-lsp/issues/3351) | Closed, completed 2026-12-24 | — | Miscompile: `tcl minify` breaks an expression continued over a backslash-newline |
| [#3352](https://github.com/bitwisecook/tcl-lsp/issues/3352) | Closed, completed 2026-12-24 | — | Miscompile: `tcl minify --aggressive` puts alias `set` commands at the top level of an iRule |
| [#3353](https://github.com/bitwisecook/tcl-lsp/issues/3353) | Closed, completed 2026-12-24 | — | Miscompile: TclVM splits a nested command at a blank inside `$a(x y)` or `${o p}` |
| [#3354](https://github.com/bitwisecook/tcl-lsp/issues/3354) | Closed, completed 2026-12-24 | — | Miscompile: O104 and O130 write a variable name that holds a space without its braces |
| [#3355](https://github.com/bitwisecook/tcl-lsp/issues/3355) | Closed, completed 2026-12-24 | — | Miscompile: O102, O109 and O129 fold `errorInfo` and `errorCode` across a command that fails |
| [#3356](https://github.com/bitwisecook/tcl-lsp/issues/3356) | Closed, completed 2026-12-24 | — | Miscompile: O100 folds the loop variable of `foreachLine` to the file name |
| [#3357](https://github.com/bitwisecook/tcl-lsp/issues/3357) | Closed, completed 2026-12-23 | — | Miscompile: O101 folds a quoted `expr` that calls a user math function to its own text |
| [#3358](https://github.com/bitwisecook/tcl-lsp/issues/3358) | Closed, completed 2026-12-24 | — | Miscompile: an iRules variable read in a later event inside `[catch {…}]` in a condition, or in `after`, is deleted |
| [#3359](https://github.com/bitwisecook/tcl-lsp/issues/3359) | Closed, completed 2026-12-29 | — | A `"` inside `${…}` or `$a(…)` ends the quoted word around it |
| [#3361](https://github.com/bitwisecook/tcl-lsp/issues/3361) | Closed, completed 2026-12-24 | — | Miscompile: O100 gives a variable read before it is set the constant it gets later |
| [#3362](https://github.com/bitwisecook/tcl-lsp/issues/3362) | Closed, completed 2026-12-24 | — | Miscompile: TclVM `break` in the step of a `for` ends the wrong loop |
| [#3363](https://github.com/bitwisecook/tcl-lsp/issues/3363) | Closed, completed 2026-12-30 | — | TclVM: `yield` in a `dict for` or `dict with` body with an `if` fails with "C stack busy" |
| [#3364](https://github.com/bitwisecook/tcl-lsp/issues/3364) | Closed, completed 2026-12-30 | — | TclVM: `tailcall` in a `dict for` or `dict with` body fails |
| [#3366](https://github.com/bitwisecook/tcl-lsp/issues/3366) | Closed, completed 2026-12-30 | — | TclVM: lrepeat 0 returns an empty list under Tcl 8.5, where tclsh raises |
| [#3367](https://github.com/bitwisecook/tcl-lsp/issues/3367) | Closed, completed 2026-12-23 | — | Miscompile: O115 unwraps an unbraced `[expr $c]`, so the text in `c` is no longer evaluated |
| [#3368](https://github.com/bitwisecook/tcl-lsp/issues/3368) | Closed, completed 2026-12-24 | — | Miscompile: O109 deletes a store that is read only in `return [proc [expr {…}]]` |
| [#3369](https://github.com/bitwisecook/tcl-lsp/issues/3369) | Closed, completed 2026-12-24 | — | Miscompile: a command name held in a variable (`$c 1 {…}`) is not seen as reading a caller's local (O125, O126) |
| [#3370](https://github.com/bitwisecook/tcl-lsp/issues/3370) | Closed, completed 2026-12-24 | — | Miscompile: O119 packs top-level `set`s into an `lassign` that O109 and O102 then remove |
| [#3371](https://github.com/bitwisecook/tcl-lsp/issues/3371) | Closed, completed 2026-12-30 | — | Miscompile: O109 deletes a store before `[break]` or `[if 1 {break}]` in a loop |
| [#3372](https://github.com/bitwisecook/tcl-lsp/issues/3372) | Closed, duplicate 2026-12-24 | — | Miscompile: `set \x6e 5` is not seen as writing `n` |
| [#3373](https://github.com/bitwisecook/tcl-lsp/issues/3373) | Closed, completed 2026-12-24 | — | W210 false negative: `regsub b $n X n` and `lassign $n n` read an unset variable |
| [#3374](https://github.com/bitwisecook/tcl-lsp/issues/3374) | Closed, completed 2026-12-23 | — | Miscompile: `tcl minify` ends a `[…]` or `"…"` in an expression at the wrong character |
| [#3375](https://github.com/bitwisecook/tcl-lsp/issues/3375) | Closed, completed 2026-12-24 | — | Miscompile: O126 deletes an array element that is read through an escaped index |
| [#3376](https://github.com/bitwisecook/tcl-lsp/issues/3376) | Closed, completed 2026-12-24 | — | TclVM: a backslash escape after a bare `$` is not decoded |
| [#3377](https://github.com/bitwisecook/tcl-lsp/issues/3377) | Closed, completed 2026-12-24 | — | TclVM: a word made of `[…]` and another substitution is split wrongly |
| [#3378](https://github.com/bitwisecook/tcl-lsp/issues/3378) | Closed, completed 2026-12-24 | — | TclVM: `switch` on an unset element with a computed key runs `default` |
| [#3379](https://github.com/bitwisecook/tcl-lsp/issues/3379) | Closed, completed 2026-12-24 | — | TclVM: `return -code break` in a substitution inside a word does not end the procedure |
| [#3380](https://github.com/bitwisecook/tcl-lsp/issues/3380) | Closed, completed 2026-12-24 | — | `tcl minify` changes a command substitution in a quoted `expr` operand with a bare `$` before a quote |
| [#3381](https://github.com/bitwisecook/tcl-lsp/issues/3381) | Closed, completed 2026-12-30 | — | Miscompile: a computed variable name in a nested script (`[catch {set $n} v]`) is not seen as a read |
| [#3382](https://github.com/bitwisecook/tcl-lsp/issues/3382) | Closed, completed 2026-12-23 | — | Miscompile: O113 treats two elements of one array as the same value (`$d(a) < $d(b)` becomes `0`) |
| [#3383](https://github.com/bitwisecook/tcl-lsp/issues/3383) | Closed, completed 2026-12-24 | — | Miscompile: a variable name written with a backslash escape is not seen as that variable (O100, O109) |
| [#3385](https://github.com/bitwisecook/tcl-lsp/issues/3385) | Closed, completed 2026-12-25 | — | Miscompile: O122 loops for ever when a procedure redefines itself through a computed name and then calls itself |
| [#3386](https://github.com/bitwisecook/tcl-lsp/issues/3386) | Closed, completed 2026-12-24 | — | Miscompile: O125 moves a `set` whose value can raise into a branch, so the error is lost |
| [#3387](https://github.com/bitwisecook/tcl-lsp/issues/3387) | Closed, completed 2026-12-24 | — | TclVM: an array index in an expression read at run time (`expr $e`) is not substituted |
| [#3389](https://github.com/bitwisecook/tcl-lsp/issues/3389) | Closed, completed 2026-12-24 | — | Miscompile: O109 deletes a store before `foreach t $a {break}`, whose loop may run no iteration |
| [#3390](https://github.com/bitwisecook/tcl-lsp/issues/3390) | Closed, completed 2026-12-24 | — | Miscompile: an iRules variable kept for the next request on the connection is deleted |
| [#3393](https://github.com/bitwisecook/tcl-lsp/issues/3393) | Closed, completed 2026-12-24 | — | Miscompile: `call p v` in an iRule deletes the variable the proc reads through `upvar` |
| [#3394](https://github.com/bitwisecook/tcl-lsp/issues/3394) | Closed, completed 2026-12-24 | — | Miscompile: O126 deletes a local that a method called through `my` reads with `upvar` or `uplevel` |
| [#3395](https://github.com/bitwisecook/tcl-lsp/issues/3395) | Closed, completed 2026-12-30 | — | TclVM: `${a($i)}` substitutes the index |
| [#3396](https://github.com/bitwisecook/tcl-lsp/issues/3396) | Closed, completed 2026-12-30 | — | TclVM: `expr` accepts two adjacent `[…]` operands with no operator |
| [#3397](https://github.com/bitwisecook/tcl-lsp/issues/3397) | Closed, completed 2026-12-30 | — | iRules: a read in a later event through a link, a computed name or an array query is not seen (O126, W211) |
| [#3400](https://github.com/bitwisecook/tcl-lsp/issues/3400) | Closed, completed 2026-12-30 | — | Miscompile: a variable name written with an escaped space or punctuation (`set a\ b 5`) is not seen as that variable |
| [#3401](https://github.com/bitwisecook/tcl-lsp/issues/3401) | Closed, completed 2026-12-30 | — | Miscompile: a write through `upvar 0` in a `catch` body is lost when the body also holds a nested script |
| [#3403](https://github.com/bitwisecook/tcl-lsp/issues/3403) | Closed, completed 2026-12-29 | — | Miscompile: O109 deletes a scalar store before `array set` on the same name, which fails on a scalar |
| [#3404](https://github.com/bitwisecook/tcl-lsp/issues/3404) | Closed, completed 2026-12-30 | — | W210 false negative: reads near a nested script that is run-time data or may not run (known limit of the nested-write fix) |
| [#3405](https://github.com/bitwisecook/tcl-lsp/issues/3405) | Closed, completed 2026-12-24 | — | Miscompile: a command in an array index (`$d([incr k])`) is not seen as changing the variable (2.2.8) |
| [#3406](https://github.com/bitwisecook/tcl-lsp/issues/3406) | Closed, completed 2026-12-30 | — | Miscompile: a global that a procedure reads through the text of its argument (`if $c`, `eval $c`) is deleted at the top level |
| [#3407](https://github.com/bitwisecook/tcl-lsp/issues/3407) | Closed, completed 2026-12-30 | — | Miscompile: code in a script argument that is not lowered (`time`, `dict with`, `namespace eval`, `uplevel #0`, `switch -matchvar`) is not seen as reading a variable |
| [#3408](https://github.com/bitwisecook/tcl-lsp/issues/3408) | Closed, completed 2026-12-30 | — | Miscompile: a value is taken for a number although an option in a variable or a trace gives it other text (`lsearch $o …`, a read trace set by a procedure) |
| [#3409](https://github.com/bitwisecook/tcl-lsp/issues/3409) | Closed, completed 2026-12-29 | — | Miscompile: `tcl minify --compact --dialect jim` renames a local but not its use in `$(…)` |
| [#3411](https://github.com/bitwisecook/tcl-lsp/issues/3411) | Closed, completed 2026-12-30 | — | Optimiser: a braced script passed to an `uplevel 1 $body` helper corrupts the file, and one caller rewrites a shared helper (2.2.8) |
| [#3412](https://github.com/bitwisecook/tcl-lsp/issues/3412) | Closed, completed 2026-12-30 | — | A namespace with `namespace ensemble create` makes the optimiser distrust every builtin in it |
| [#3413](https://github.com/bitwisecook/tcl-lsp/issues/3413) | Closed, completed 2026-12-30 | — | W210 false negative: an iRule handler that reads before any store is silent when a later handler reads the same variable after it |
| [#3415](https://github.com/bitwisecook/tcl-lsp/issues/3415) | Closed, completed 2026-12-30 | — | Optimiser: a store is deleted before a loop jump made by computed code, a callback, a trace or a forwarded method |
| [#3416](https://github.com/bitwisecook/tcl-lsp/issues/3416) | Closed, completed 2026-12-30 | — | Optimiser: a read is folded although a helper put a write trace on the variable |
| [#3420](https://github.com/bitwisecook/tcl-lsp/issues/3420) | Closed, completed 2026-12-29 | — | Miscompile: under Jim the optimiser does not see that `[set x 7]` or `lassign` writes its variable (O100, O102) |
| [#3421](https://github.com/bitwisecook/tcl-lsp/issues/3421) | Closed, completed 2026-12-25 | — | False E002/E003 on a call of a coroutine or child interpreter that has a builtin's name |
| [#3422](https://github.com/bitwisecook/tcl-lsp/issues/3422) | Closed, completed 2026-12-24 | — | Miscompile: a store is deleted (O108) while the store that reads it is kept, because of a rewrite in another procedure |
| [#3423](https://github.com/bitwisecook/tcl-lsp/issues/3423) | Closed, completed 2026-12-24 | — | Miscompile: O109 deletes a store that is read only in a braced word of a multi-word `expr` (`expr {$k} + 1`) |
| [#3425](https://github.com/bitwisecook/tcl-lsp/issues/3425) | Closed, completed 2026-12-24 | — | Miscompile: O109 empties a `try` body whose result an `on ok` variable receives |
| [#3426](https://github.com/bitwisecook/tcl-lsp/issues/3426) | Closed, completed 2026-12-29 | — | Miscompile: `expr` identities change how a number is spelled (`0x10 ** 1`, `0 + 010`) |
| [#3436](https://github.com/bitwisecook/tcl-lsp/issues/3436) | Closed, completed 2026-12-30 | — | Miscompile: a global written through `upvar 0 ::name`, or through `upvar #0` in `if {[catch {f}]}`, keeps its old value |
| [#3437](https://github.com/bitwisecook/tcl-lsp/issues/3437) | Closed, completed 2026-12-30 | — | Miscompile: `upvar $level n m` with a computed level that selects the current frame is not seen as an alias of `n` |
| [#3439](https://github.com/bitwisecook/tcl-lsp/issues/3439) | Closed, completed 2026-12-24 | — | Miscompile and false W220: O109 deletes a store that only the index of an array write reads (`set arr($i) 1`) |
| [#3441](https://github.com/bitwisecook/tcl-lsp/issues/3441) | Closed, completed 2026-12-25 | — | Miscompile: a store is moved past a condition that calls a procedure whose `upvar` is run by `eval` or `uplevel 0` |
| [#3443](https://github.com/bitwisecook/tcl-lsp/issues/3443) | Closed, completed 2026-12-30 | — | TclVM miscompile: `dict update` with commands after a `return` in its body fails with a stack underflow |
| [#3444](https://github.com/bitwisecook/tcl-lsp/issues/3444) | Closed, completed 2026-12-24 | — | Miscompile: a store read only by `\[set v\]` in a quoted `switch` clause list is deleted (O109) |
| [#3446](https://github.com/bitwisecook/tcl-lsp/issues/3446) | Closed, completed 2026-12-24 | — | Miscompile: O109 deletes a store read in `[expr {…}]` in an `incr` amount or a `foreach` list |
| [#3447](https://github.com/bitwisecook/tcl-lsp/issues/3447) | Closed, completed 2026-12-24 | — | Miscompile: O126 deletes an array that only `array for` reads (Tcl 9.0) |
| [#3450](https://github.com/bitwisecook/tcl-lsp/issues/3450) | Closed, completed 2026-12-29 | — | Miscompile: a `proc` in the body of a nested builtin (`[if 1 {proc llength …}]`) does not stop folding of the builtin |
| [#3451](https://github.com/bitwisecook/tcl-lsp/issues/3451) | Closed, completed 2026-12-24 | — | Miscompile: `[array exists a]` in a condition folds to 0 after `incr a($i)`, a loop or a `catch` that binds an element with a computed key |
| [#3452](https://github.com/bitwisecook/tcl-lsp/issues/3452) | Closed, completed 2026-12-24 | — | Miscompile: O124 comments out a proc that an iRule runs with `call $name` |
| [#3453](https://github.com/bitwisecook/tcl-lsp/issues/3453) | Closed, completed 2026-12-30 | — | Miscompile: O126 deletes an iRule variable that another iRule on the same virtual server reads |
| [#3454](https://github.com/bitwisecook/tcl-lsp/issues/3454) | Closed, completed 2026-12-29 | — | `tcl opt` changes the spelling of a parenthesised number, `expr {(1.50)}` |
| [#3455](https://github.com/bitwisecook/tcl-lsp/issues/3455) | Closed, completed 2026-12-29 | — | Miscompile: two files from `tcl minify --aggressive` overwrite each other's alias variables |
| [#3456](https://github.com/bitwisecook/tcl-lsp/issues/3456) | Closed, completed 2026-12-25 | — | Miscompile: calls watched by an execution trace (`trace add execution`) are folded or deleted |
| [#3457](https://github.com/bitwisecook/tcl-lsp/issues/3457) | Closed, completed 2026-12-24 | — | Miscompile: a variable that an iRule proc changes through `call` and `upvar` keeps its old value (O100, O112) |
| [#3458](https://github.com/bitwisecook/tcl-lsp/issues/3458) | Closed, completed 2026-12-25 | — | Completion offers nothing in a procedure defined inside a TclOO method |
| [#3459](https://github.com/bitwisecook/tcl-lsp/issues/3459) | Closed, completed 2026-12-25 | — | Find References misses calls in files the workspace scan has not reached yet |
| [#3460](https://github.com/bitwisecook/tcl-lsp/issues/3460) | Closed, completed 2026-12-25 | — | A diagnostics run that panics never settles: no publication and no timing line |
| [#3461](https://github.com/bitwisecook/tcl-lsp/issues/3461) | Closed, completed 2026-12-30 | — | TclVM: under 8.4, `continue` in the step of a nested `for` continues the outer loop instead of failing |
| [#3462](https://github.com/bitwisecook/tcl-lsp/issues/3462) | Closed, completed 2026-12-30 | — | Analysis time grows quadratically with the number of `if` commands in one procedure (tcllib `filetypes.tcl` does not finish) |
| [#3463](https://github.com/bitwisecook/tcl-lsp/issues/3463) | Closed, completed 2026-12-24 | — | Miscompile: a write after a brace, `#` or `;` in a quoted word or `subst` template is not seen (`puts "x {[incr i]}"`) (2.2.8) |
| [#3464](https://github.com/bitwisecook/tcl-lsp/issues/3464) | Closed, completed 2026-12-24 | — | Miscompile: O109 deletes a store read in the array index of `return -code … $a([expr {$k}])` when dead code after it reads the variable |
| [#3465](https://github.com/bitwisecook/tcl-lsp/issues/3465) | Closed, duplicate 2026-12-24 | — | iRules: `tcl opt` deletes a variable that another iRule on the same virtual server may read (O126) |
| [#3466](https://github.com/bitwisecook/tcl-lsp/issues/3466) | Closed, completed 2026-12-24 | — | W210 false negative: `subst -nocommands` is read as if it ran the commands in its template |
| [#3467](https://github.com/bitwisecook/tcl-lsp/issues/3467) | Closed, completed 2026-12-24 | — | W210 false positive: `catch {info exists x}` counts as a read of `x` |
| [#3468](https://github.com/bitwisecook/tcl-lsp/issues/3468) | Closed, completed 2026-12-30 | — | W210 false positive: an imported `testConstraint` inside `if` or `foreach` does not guard the test body |
| [#3469](https://github.com/bitwisecook/tcl-lsp/issues/3469) | Closed, completed 2026-12-30 | — | W210 false positive: top-level code reads a variable that a tcltest body set |
| [#3470](https://github.com/bitwisecook/tcl-lsp/issues/3470) | Closed, completed 2026-12-30 | — | W210 false negative: an `upvar` helper inside `catch` that always fails before it writes silences the read (since #3269) |
| [#3471](https://github.com/bitwisecook/tcl-lsp/issues/3471) | Open | 02 | W210 false negatives: a read stays silent after a helper that unsets the variable, a constraint behind a constant variable, or a loop over `[list]` |
| [#3472](https://github.com/bitwisecook/tcl-lsp/issues/3472) | Closed, completed 2026-12-24 | — | Miscompile and false W220: O109 deletes a store before a `try` with a `-` handler that names the variable |
| [#3473](https://github.com/bitwisecook/tcl-lsp/issues/3473) | Closed, completed 2026-12-30 | — | T100 false negative: a variable written by a nested command in a condition or a `set` value (`while {[gets stdin a] >= 0} {eval $a}`) |
| [#3474](https://github.com/bitwisecook/tcl-lsp/issues/3474) | Closed, completed 2026-12-30 | — | T100 false negative: taint is lost through the variables of `regexp`, `regsub`, `scan` and `binary scan` |
| [#3475](https://github.com/bitwisecook/tcl-lsp/issues/3475) | Closed, completed 2026-12-29 | — | T100 false positive: a value replaced later in the same nested loop body (PR #3419 only) |
| [#3476](https://github.com/bitwisecook/tcl-lsp/issues/3476) | Closed, completed 2026-12-24 | — | W211 is lost or on the wrong line for `eval [list …]` in a script passed to an `uplevel` helper |
| [#3478](https://github.com/bitwisecook/tcl-lsp/issues/3478) | Closed, completed 2026-12-24 | — | Miscompile: O126 and O109 delete a variable that a helper reads through `[uplevel 1 …]` (2.2.8) |
| [#3479](https://github.com/bitwisecook/tcl-lsp/issues/3479) | Closed, completed 2026-12-24 | — | Miscompile: O122 turns recursion into a loop when a TclOO method or `::tcl::info::level` looks at the frame |
| [#3480](https://github.com/bitwisecook/tcl-lsp/issues/3480) | Closed, completed 2026-12-30 | — | Miscompile on Tcl 8.4 and 8.5: `\x20b` in a list element is read as `\x20` and `b` |
| [#3481](https://github.com/bitwisecook/tcl-lsp/issues/3481) | Closed, completed 2026-12-24 | — | TclVM miscompile: a nested command splits the word `[cmd]\ y` at the escaped space |
| [#3482](https://github.com/bitwisecook/tcl-lsp/issues/3482) | Closed, completed 2026-12-30 | — | TclVM on Tcl 8.4 and 8.5: an unbraced condition fails when a letter a to f follows the quote (`if $t=="b"`) |
| [#3483](https://github.com/bitwisecook/tcl-lsp/issues/3483) | Closed, completed 2026-12-30 | — | TclVM: `foreachLine`, `readFile` and `writeFile` do not exist under Tcl 9.0 and 9.1 |
| [#3484](https://github.com/bitwisecook/tcl-lsp/issues/3484) | Closed, completed 2026-12-30 | — | TclVM: `08` and `09` as a condition are accepted or rejected in the wrong releases |
| [#3485](https://github.com/bitwisecook/tcl-lsp/issues/3485) | Closed, completed 2026-12-30 | — | TclVM on Tcl 8.4: `NaN` is not read as a number in expressions |
| [#3486](https://github.com/bitwisecook/tcl-lsp/issues/3486) | Closed, completed 2026-12-30 | — | TclVM on Tcl 8.4: namespaces and commands of later releases exist (`::tcl::mathfunc`, `::tcl::string::length`) |
| [#3487](https://github.com/bitwisecook/tcl-lsp/issues/3487) | Closed, completed 2026-12-30 | — | TclVM: error text for a value that is not a boolean differs from Tcl |
| [#3488](https://github.com/bitwisecook/tcl-lsp/issues/3488) | Closed, completed 2026-12-24 | — | O122: recursion that Tcl stops with an error becomes a loop that never ends |
| [#3489](https://github.com/bitwisecook/tcl-lsp/issues/3489) | Closed, completed 2026-12-29 | — | `tcl opt` rewrites a script that has a missing brace, and the result can run |
| [#3490](https://github.com/bitwisecook/tcl-lsp/issues/3490) | Closed, completed 2026-12-29 | — | Miscompile: `tcl minify` shortens iRule words that BIG-IP does not accept (`class m`, `HTTP::header e`, `lsearch -e`) (2.2.8) |
| [#3491](https://github.com/bitwisecook/tcl-lsp/issues/3491) | Closed, completed 2026-12-29 | — | Miscompile: `tcl minify --aggressive` ends a string at the wrong character when a non-ASCII constant is put before `\}` or `\{` |
| [#3492](https://github.com/bitwisecook/tcl-lsp/issues/3492) | Closed, completed 2026-12-29 | — | Miscompile: `tcl minify --aggressive` turns `"\x4$l"` into `x41` when `l` is a constant |
| [#3493](https://github.com/bitwisecook/tcl-lsp/issues/3493) | Closed, completed 2026-12-29 | — | `tcl minify --compact` and `--aggressive` rename a name but miss a use that spells it another way |
| [#3494](https://github.com/bitwisecook/tcl-lsp/issues/3494) | Closed, completed 2026-12-29 | — | `tcl minify` loses the meaning of a backslash at the very end of a file |
| [#3495](https://github.com/bitwisecook/tcl-lsp/issues/3495) | Closed, completed 2026-12-25 | — | Miscompile: a store is deleted though a procedure reads it through a script held in a variable (`eval $s` with `upvar`) |
| [#3496](https://github.com/bitwisecook/tcl-lsp/issues/3496) | Closed, completed 2026-12-25 | — | Miscompile: O125 moves a store past a condition whose procedure unsets, links or builds a script on it |
| [#3497](https://github.com/bitwisecook/tcl-lsp/issues/3497) | Closed, completed 2026-12-24 | — | Miscompile: in an iRule, `\x0a` before a hex letter is read with the Tcl 8.4 rule, but BIG-IP takes two digits (2.2.8) |
| [#3498](https://github.com/bitwisecook/tcl-lsp/issues/3498) | Closed, completed 2026-12-29 | — | `tcl minify` writes `proc p {n}{…}`, and BIG-IP refuses that iRule over REST (2.2.8) |
| [#3499](https://github.com/bitwisecook/tcl-lsp/issues/3499) | Closed, completed 2026-12-29 | — | iRule test harness: `~`, unary `-` and `+` before a word comparison are grouped differently from BIG-IP |
| [#3500](https://github.com/bitwisecook/tcl-lsp/issues/3500) | Closed, completed 2026-12-30 | — | Miscompile on Tcl 8.4 to 8.6: `regexp -all {\Aa} aaa` is folded to 1, but Tcl counts 3 (`\A`, `\m`, `\y` after a resumed search) |
| [#3502](https://github.com/bitwisecook/tcl-lsp/issues/3502) | Closed, completed 2026-12-30 | — | Runtimes: three regular-expression error messages use the Tcl 9 wording under Tcl 8 |
| [#3504](https://github.com/bitwisecook/tcl-lsp/issues/3504) | Closed, completed 2026-12-30 | — | TclVM: `-errorline`, the procedure line of a stray `break`, and the order of the return options differ from Tcl |
| [#3505](https://github.com/bitwisecook/tcl-lsp/issues/3505) | Closed, completed 2026-12-24 | — | TclVM miscompile: an escaped space at the end of a nested command is read as a backslash (`[split $line \ ]`) (2.2.8) |
| [#3506](https://github.com/bitwisecook/tcl-lsp/issues/3506) | Closed, completed 2026-12-30 | — | Miscompile: a write in an escaped `[…]` of a quoted `subst` template is not seen (`subst "\[set i 7]"`) |
| [#3507](https://github.com/bitwisecook/tcl-lsp/issues/3507) | Closed, completed 2026-12-30 | — | Miscompile: a call inside `[expr {[f] + 1}]` in a procedure hides the global that `f` changes (O102, O109) (2.2.8) |
| [#3508](https://github.com/bitwisecook/tcl-lsp/issues/3508) | Closed, completed 2026-12-25 | — | `tcl opt` deletes or corrupts a `switch` whose clause list is computed (2.2.8) |
| [#3511](https://github.com/bitwisecook/tcl-lsp/issues/3511) | Closed, completed 2026-12-25 | — | Renaming a global procedure defined as `proc ::name` inside a namespace drops the `::` |
| [#3512](https://github.com/bitwisecook/tcl-lsp/issues/3512) | Closed, completed 2026-12-30 | — | TclVM: `yield` in a TclOO method, `namespace eval` or `source` fails with "C stack busy" |
| [#3513](https://github.com/bitwisecook/tcl-lsp/issues/3513) | Closed, completed 2026-12-24 | — | False W210 since #3391: a loop variable set by an object method (`$t walk root n {…}`) (2.2.8) |
| [#3514](https://github.com/bitwisecook/tcl-lsp/issues/3514) | Closed, completed 2026-12-30 | — | tcl opt breaks a program that gives a Tcllib command a variable by name (`cmdline::getopt args …`) (2.2.8) |
| [#3515](https://github.com/bitwisecook/tcl-lsp/issues/3515) | Closed, completed 2026-12-29 | — | S101 on a `foreach` element of an integer list when the loop body calls unseen code (2.2.8) |
| [#3516](https://github.com/bitwisecook/tcl-lsp/issues/3516) | Closed, completed 2026-12-29 | — | Miscompile: O126 deletes a variable whose name reaches an `upvar` helper through another variable (`foreach nm {d e} {p $nm}`) (2.2.8) |
| [#3517](https://github.com/bitwisecook/tcl-lsp/issues/3517) | Closed, completed 2026-12-29 | — | Miscompile: O126 deletes a variable set in the branches of an `if`, when a method or a computed `uplevel` reads it (2.2.8) |
| [#3518](https://github.com/bitwisecook/tcl-lsp/issues/3518) | Closed, completed 2026-12-30 | — | tclvm: `file delete` removes a directory that is not empty without `-force` |
| [#3519](https://github.com/bitwisecook/tcl-lsp/issues/3519) | Closed, completed 2026-12-30 | — | Standalone runtime: `dict map`, `dict with`, `dict update`, `dict filter` and alias calls differ from C Tcl |
| [#3520](https://github.com/bitwisecook/tcl-lsp/issues/3520) | Closed, completed 2026-12-30 | — | Miscompile: O109 deletes a `::set` store when the namespace has its own `set` procedure and calls it for the same name |
| [#3521](https://github.com/bitwisecook/tcl-lsp/issues/3521) | Closed, completed 2026-12-30 | — | Miscompile: O109 deletes a scalar store before `catch {…} k(1)`, which fails on a scalar |
| [#3523](https://github.com/bitwisecook/tcl-lsp/issues/3523) | Closed, completed 2026-12-30 | — | Miscompile: a store that a `try` body reads is deleted when `finally` sets the variable in a nested command (`finally {puts [set z 9]}`) |
| [#3524](https://github.com/bitwisecook/tcl-lsp/issues/3524) | Closed, completed 2026-12-30 | — | Miscompile: an array element with a computed key as a `try` handler variable or an `upvar 0` target (`on error a($i)`, `upvar 0 a($i) z`) |
| [#3528](https://github.com/bitwisecook/tcl-lsp/issues/3528) | Closed, completed 2026-12-29 | — | CI: `test-session-start.sh` fails at random: it reads the hook log before the background `tee` has written it |
| [#3529](https://github.com/bitwisecook/tcl-lsp/issues/3529) | Closed, completed 2026-12-30 | — | Miscompile: a `catch` in a condition jumps to the end of a later `catch` command, so code runs out of order and twice (2.2.8) |
| [#3530](https://github.com/bitwisecook/tcl-lsp/issues/3530) | Closed, completed 2026-12-30 | — | Standalone runtime: coroutine error traces, `tailcall` in methods and recursive methods differ from C Tcl |
| [#3531](https://github.com/bitwisecook/tcl-lsp/issues/3531) | Closed, completed 2026-12-30 | — | `tcl opt`: a line break in a pattern ends the comment of the rewrite summary, and the rest runs as code |
| [#3532](https://github.com/bitwisecook/tcl-lsp/issues/3532) | Closed, completed 2026-12-30 | — | Miscompile: a store in a word of a command that raises is ignored (`catch {error [set z 9]}; puts $z`) |
| [#3533](https://github.com/bitwisecook/tcl-lsp/issues/3533) | Closed, completed 2026-12-30 | — | T100/T101 false positive: `[incr n]` beside a tainted word of the same command taints `n` |
| [#3535](https://github.com/bitwisecook/tcl-lsp/issues/3535) | Closed, completed 2026-12-30 | — | W210 false positive: a variable set in a `try` body and read after `try … finally` |
| [#3536](https://github.com/bitwisecook/tcl-lsp/issues/3536) | Closed, completed 2026-12-30 | — | tclvm has no timerate command, and the standalone runtime defines it before 9.0 |
| [#3537](https://github.com/bitwisecook/tcl-lsp/issues/3537) | Closed, completed 2026-12-30 | — | Standalone runtime ignores tcl_precision |
| [#3538](https://github.com/bitwisecook/tcl-lsp/issues/3538) | Closed, completed 2026-12-30 | — | W210 false positive: a global set in a `namespace eval` or `uplevel #0` body, or in a file sourced there, and read at the top level |
| [#3539](https://github.com/bitwisecook/tcl-lsp/issues/3539) | Closed, completed 2026-12-31 | — | Rename breaks the program: exported and imported names, a braced procedure name, a method called through `my` or an object, and a variable read in `namespace eval` |
| [#3540](https://github.com/bitwisecook/tcl-lsp/issues/3540) | Closed, completed 2026-12-30 | — | Completion offers no subcommands after `;`, in one-line bodies, and in the bodies of `try`, `time`, `after`, `oo::define` and a bracketed `catch` |
| [#3541](https://github.com/bitwisecook/tcl-lsp/issues/3541) | Closed, completed 2026-12-30 | — | False W210 since v2.2.7: a variable set and read in a `switch` arm of a script given to an object method (`$t walk root n {…}`) (2.2.8) |
| [#3542](https://github.com/bitwisecook/tcl-lsp/issues/3542) | Closed, completed 2026-12-30 | — | tclvm: `file copy`, `rename`, `attributes`, `stat` and ten more subcommands are missing |
| [#3546](https://github.com/bitwisecook/tcl-lsp/issues/3546) | Closed, completed 2026-12-29 | — | vivado dialect doesn't appropriately handle set_property with -dict arg. |
| [#3548](https://github.com/bitwisecook/tcl-lsp/issues/3548) | Closed, completed 2026-12-30 | — | Optimise and taint-check scripts inside tcltest tests |
| [#3550](https://github.com/bitwisecook/tcl-lsp/issues/3550) | Closed, completed 2026-12-30 | — | `tcl diag` never finishes on a loop that swaps Tk widget commands with `rename` |
| [#3551](https://github.com/bitwisecook/tcl-lsp/issues/3551) | Closed, completed 2026-12-30 | — | W140 is missing for an eval inside `if`, a loop or `catch` after a called procedure deletes the child |
| [#3552](https://github.com/bitwisecook/tcl-lsp/issues/3552) | Closed, completed 2026-12-30 | — | Find References on a method takes seconds in a large class (regression from #3544) (2.2.8) |
| [#3555](https://github.com/bitwisecook/tcl-lsp/issues/3555) | Closed, completed 2026-12-30 | — | False W123 in the server for a command that a spec pack's definer creates in the same file |
| [#3556](https://github.com/bitwisecook/tcl-lsp/issues/3556) | Closed, completed 2026-12-30 | — | LSP server: an opened document misses diagnostics (I230) until its first edit |
| [#3557](https://github.com/bitwisecook/tcl-lsp/issues/3557) | Closed, completed 2026-12-29 | — | False E002 when a procedure is renamed and then wrapped: the renamed one is checked against the new definition's arguments |
| [#3559](https://github.com/bitwisecook/tcl-lsp/issues/3559) | Closed, completed 2026-12-30 | — | W210 false positive: a variable set in a `catch` body that also has an `if` or a loop |
| [#3560](https://github.com/bitwisecook/tcl-lsp/issues/3560) | Closed, completed 2026-12-30 | — | TclVM: an array trace fires again from its own callback when the element does not exist yet |
| [#3561](https://github.com/bitwisecook/tcl-lsp/issues/3561) | Closed, completed 2026-12-30 | — | Both runtimes: `glob` order, plain paths and `-types` differ from C Tcl |
| [#3562](https://github.com/bitwisecook/tcl-lsp/issues/3562) | Closed, completed 2026-12-30 | — | TclVM: `pid`, `info hostname` and `info nameofexecutable` are missing or empty, so `tcltest` files cannot run |
| [#3563](https://github.com/bitwisecook/tcl-lsp/issues/3563) | Closed, completed 2026-12-30 | — | T100 false negative: tainted data stored in a global array element by one procedure and read by another |
| [#3564](https://github.com/bitwisecook/tcl-lsp/issues/3564) | Closed, completed 2026-12-30 | — | W210 false negative: three `tcltest` constraints that do not prove a variable set still hide the read |
| [#3565](https://github.com/bitwisecook/tcl-lsp/issues/3565) | Closed, completed 2026-12-30 | — | Miscompile: a `catch` or `try` handler variable literally named `$i` or `${i}` is taken as `i` |
| [#3566](https://github.com/bitwisecook/tcl-lsp/issues/3566) | Closed, completed 2026-12-30 | — | Miscompile: a store is deleted though a procedure reads it through `upvar` in a helper's `uplevel` script or in `apply` |
| [#3567](https://github.com/bitwisecook/tcl-lsp/issues/3567) | Closed, completed 2026-12-30 | — | Find References misses a call in a pack command's body right after both files are opened |
| [#3568](https://github.com/bitwisecook/tcl-lsp/issues/3568) | Closed, completed 2026-12-30 | — | Lost W210, W211 and W220 in every file that has a computed procedure name (`proc $name …`) (2.2.8) |
| [#3569](https://github.com/bitwisecook/tcl-lsp/issues/3569) | Closed, completed 2026-12-30 | — | References and rename across files mix two procedures that had one name in turn |
| [#3570](https://github.com/bitwisecook/tcl-lsp/issues/3570) | Closed, completed 2026-12-30 | — | Miscompile: O101 rewrites `if ![info exists a] …` to `if 0] …`, a syntax error (2.2.8) |
| [#3571](https://github.com/bitwisecook/tcl-lsp/issues/3571) | Closed, completed 2026-12-30 | — | Performance: deeply nested `namespace eval` bodies are lowered again at every level |
| [#3573](https://github.com/bitwisecook/tcl-lsp/issues/3573) | Closed, completed 2026-12-30 | — | TclVM: `array set` on a scalar names the element when its `catch` is inside another command's word (8.6+) |
| [#3574](https://github.com/bitwisecook/tcl-lsp/issues/3574) | Closed, completed 2026-12-31 | — | Lost W210: an `unset` directly before the read, in a loop that also runs a computed `switch` or `if` body inside `[…]` |
| [#3575](https://github.com/bitwisecook/tcl-lsp/issues/3575) | Closed, completed 2026-12-30 | — | W210 missed: an unused `upvar` link, `append a`, `lset a 0 1`, and a nested `catch {dict with …}` |
| [#3582](https://github.com/bitwisecook/tcl-lsp/issues/3582) | Closed, completed 2026-12-30 | — | objdefine body highlighting (2.2.8) |
| [#3586](https://github.com/bitwisecook/tcl-lsp/issues/3586) | Closed, completed 2026-12-30 | — | Performance: `tcl diag` doubles its time with each level of a script nested in `[…]` |
| [#3590](https://github.com/bitwisecook/tcl-lsp/issues/3590) | Closed, completed 2026-12-30 | — | Lost W210: a script that `catch {after 0 {…}}`, `catch {uplevel #0 {…}}` or `catch {namespace eval q {…}}` runs |
| [#3591](https://github.com/bitwisecook/tcl-lsp/issues/3591) | Closed, completed 2026-12-30 | — | BIG-IP: a lone `"` in an iRule hides every object after it from `f5-query` and `validate` (2.2.8) |
| [#3592](https://github.com/bitwisecook/tcl-lsp/issues/3592) | Open | 01 | Miscompile: a procedure defined again in a branch that does not run hides what the first definition rebinds (`minify`, O101) |
| [#3593](https://github.com/bitwisecook/tcl-lsp/issues/3593) | Closed, completed 2026-12-30 | — | W210 false positive: a parameter of a procedure that another procedure defines |
| [#3594](https://github.com/bitwisecook/tcl-lsp/issues/3594) | Closed, completed 2026-12-30 | — | `tcl format` and `tcl minify` drop the quotation marks of a quoted word after `{*}` (2.2.8) |
| [#3595](https://github.com/bitwisecook/tcl-lsp/issues/3595) | Closed, completed 2026-12-30 | — | `tcl format` changes strings and commands inside a long condition when it wraps it (2.2.8) |
| [#3596](https://github.com/bitwisecook/tcl-lsp/issues/3596) | Closed, completed 2026-12-30 | — | `tcl format` changes values: a trimmed blank after a backslash, a line split inside a string (2.2.8) |
| [#3597](https://github.com/bitwisecook/tcl-lsp/issues/3597) | Closed, completed 2026-12-30 | — | `tcl minify` turns the rest of an expression into a comment (Tcl 9.0) (2.2.8) |
| [#3598](https://github.com/bitwisecook/tcl-lsp/issues/3598) | Closed, completed 2026-12-30 | — | False E003: `cleanupTests 1` and `runAllTests SHELL` are reported as too many arguments (2.2.8) |
| [#3599](https://github.com/bitwisecook/tcl-lsp/issues/3599) | Closed, completed 2026-12-30 | — | False errors in tcltest bodies that are meant to fail: `-errorCode`, and `catch` in a test (2.2.8) |
| [#3600](https://github.com/bitwisecook/tcl-lsp/issues/3600) | Closed, completed 2026-12-30 | — | Editor features and W210 treat an imported command differently from its qualified name (`customMatch`, `test`) (2.2.8) |
| [#3601](https://github.com/bitwisecook/tcl-lsp/issues/3601) | Closed, completed 2026-12-30 | — | Tests with all options in one word are not analysed, and a rename misses calls in them (2.2.8) |
| [#3602](https://github.com/bitwisecook/tcl-lsp/issues/3602) | Closed, completed 2026-12-30 | — | False E003 when a command name is deleted, used again and deleted again (2.2.8) |
| [#3603](https://github.com/bitwisecook/tcl-lsp/issues/3603) | Closed, completed 2026-12-30 | — | `tcl format` options: `enforceBracedVariables` and `enforceBracedExpr` change what some words mean |
| [#3604](https://github.com/bitwisecook/tcl-lsp/issues/3604) | Closed, completed 2026-12-30 | — | Format Selection breaks a program when the selection starts or ends inside a command (2.2.8) |
| [#3605](https://github.com/bitwisecook/tcl-lsp/issues/3605) | Closed, completed 2026-12-30 | — | Miscompile: O107 deletes the code after a loop or condition on an instance variable that `my` or `next` changes (also false W241 and I230) (2.2.8) |
| [#3606](https://github.com/bitwisecook/tcl-lsp/issues/3606) | Closed, completed 2026-12-30 | — | Rename and references miss a variable used as the command word (`$o method`), so the rename breaks the program (2.2.8) |
| [#3607](https://github.com/bitwisecook/tcl-lsp/issues/3607) | Closed, completed 2026-12-30 | — | False W140: a loop creates the child interpreter again before the next pass evaluates in it |
| [#3608](https://github.com/bitwisecook/tcl-lsp/issues/3608) | Open | 05 | W140 is missing for an eval of a deleted child in `switch`, `finally` or a substituted `catch` |
| [#3609](https://github.com/bitwisecook/tcl-lsp/issues/3609) | Closed, completed 2026-12-30 | — | False E003: `package vsatisfies` with several requirements is valid from Tcl 8.5 |
| [#3610](https://github.com/bitwisecook/tcl-lsp/issues/3610) | Closed, completed 2026-12-30 | — | False E002: a last operand spelled like an option (`namespace which -command`, `string equal -nocase $x`) |
| [#3611](https://github.com/bitwisecook/tcl-lsp/issues/3611) | Closed, completed 2026-12-30 | — | False E004: `if` with `{*}` counts the expanded list as one word |
| [#3612](https://github.com/bitwisecook/tcl-lsp/issues/3612) | Closed, completed 2026-12-30 | — | False W127: unique prefixes that Tcl accepts (`fileevent $f r`, `chan event`, `try`, `zlib`) |
| [#3613](https://github.com/bitwisecook/tcl-lsp/issues/3613) | Closed, completed 2026-12-30 | — | False W127: Tk option values that Tk accepts as a prefix (`-anchor c`, `-relief sun`) |
| [#3614](https://github.com/bitwisecook/tcl-lsp/issues/3614) | Closed, completed 2026-12-30 | — | False W100, W123, W125, W126 and W127: argument checks read a `{*}` word as one word |
| [#3615](https://github.com/bitwisecook/tcl-lsp/issues/3615) | Closed, completed 2026-12-30 | — | Shortened and qualified TclOO definition words are not highlighted, folded or fully checked (2.2.8) |
| [#3616](https://github.com/bitwisecook/tcl-lsp/issues/3616) | Closed, completed 2026-12-30 | — | False W308 for methods of a class built by a loop, a string, a helper procedure or [self] (2.2.8) |
| [#3617](https://github.com/bitwisecook/tcl-lsp/issues/3617) | Closed, completed 2026-12-31 | — | Renaming a method, instance variable, property or class misses many TclOO uses and breaks the program (2.2.8) |
| [#3618](https://github.com/bitwisecook/tcl-lsp/issues/3618) | Closed, completed 2026-12-31 | — | Methods and constructors have no signature help, thin hover, and completion and definition gaps (2.2.8) |
| [#3619](https://github.com/bitwisecook/tcl-lsp/issues/3619) | Closed, completed 2026-12-31 | — | TclOO errors that Tcl always raises are not reported (2.2.8) |
| [#3620](https://github.com/bitwisecook/tcl-lsp/issues/3620) | Closed, completed 2026-12-30 | — | Runtimes: `namespace forget` keeps an imported command in the standalone runtime, and `tclvm` misses the first link of an import chain |
| [#3621](https://github.com/bitwisecook/tcl-lsp/issues/3621) | Closed, completed 2026-12-30 | — | `tclvm` cannot load packages of the library named by `TCL_LIBRARY` (`package require tcltest`) until `init.tcl` is sourced |
| [#3622](https://github.com/bitwisecook/tcl-lsp/issues/3622) | Closed, completed 2026-12-30 | — | Runtimes: TclOO of Tcl 9.0 is incomplete (`classmethod`, `initialise`, `oo::singleton`, `oo::abstract`, private methods) |
| [#3623](https://github.com/bitwisecook/tcl-lsp/issues/3623) | Closed, completed 2026-12-30 | — | False E002, E004 and E005: `{*}` in a script built with `[list …]` counts as one word |
| [#3625](https://github.com/bitwisecook/tcl-lsp/issues/3625) | Open | 16 | tclvm needs 1.6 seconds to source tcltest.tcl, almost all of it in the compiler's whole-file analyses |
| [#3626](https://github.com/bitwisecook/tcl-lsp/issues/3626) | Closed, completed 2026-12-30 | — | Runtimes: a procedure that returns `expr {(1.50)}` gives `1.5`; Tcl 8.5 and later give `1.50` |
| [#3628](https://github.com/bitwisecook/tcl-lsp/issues/3628) | Closed, completed 2026-12-30 | — | Unrelated files in a workspace change each other's reports: false E002/E003 and a hidden W210 (editor and `tcl diag`) |
| [#3629](https://github.com/bitwisecook/tcl-lsp/issues/3629) | Closed, completed 2026-12-30 | — | T100 false negative: taint is lost when a variable is passed by name to a procedure (`upvar`) (2.2.8) |
| [#3630](https://github.com/bitwisecook/tcl-lsp/issues/3630) | Closed, completed 2026-12-30 | — | Rename and references miss the variable in `unset v`, so the rename breaks the program |
| [#3631](https://github.com/bitwisecook/tcl-lsp/issues/3631) | Closed, completed 2026-12-30 | — | False W123: a procedure called in `[namespace eval n {f 1}]` is looked up outside `n` (2.2.8) |
| [#3634](https://github.com/bitwisecook/tcl-lsp/issues/3634) | Closed, completed 2026-12-30 | — | Both runtimes: step traces miss the member command that a built-in ensemble runs (`string length` as `::tcl::string::length`) |
| [#3635](https://github.com/bitwisecook/tcl-lsp/issues/3635) | Closed, completed 2026-12-30 | — | Both runtimes: a replaced or removed ensemble member (`::tcl::string::length`) is ignored by `string length` |
| [#3636](https://github.com/bitwisecook/tcl-lsp/issues/3636) | Closed, completed 2026-12-30 | — | `tcl opt` forwards a global past `update` when an event handler was scheduled by code kept in a variable |
| [#3637](https://github.com/bitwisecook/tcl-lsp/issues/3637) | Closed, completed 2026-12-30 | — | `tcl opt` folds a builtin or a procedure that a stored script replaces |
| [#3638](https://github.com/bitwisecook/tcl-lsp/issues/3638) | Closed, completed 2026-12-30 | — | `tcl opt` folds `[info exists a($k)]` when `$k` is not set, which hides the error |
| [#3639](https://github.com/bitwisecook/tcl-lsp/issues/3639) | Closed, completed 2026-12-30 | — | Optimiser: unwrapping a top-level `if 1 {…}` changes how `expr {(1.50)}` prints |
| [#3640](https://github.com/bitwisecook/tcl-lsp/issues/3640) | Closed, completed 2026-12-30 | — | TclVM: `lappend` copies the whole list on each call |
| [#3641](https://github.com/bitwisecook/tcl-lsp/issues/3641) | Closed, completed 2026-12-30 | — | Both runtimes search a dictionary from the start; TclVM copies it on each `dict set` |
| [#3642](https://github.com/bitwisecook/tcl-lsp/issues/3642) | Closed, completed 2026-12-30 | — | W210 misses four reads after a link or a script in another frame |
| [#3644](https://github.com/bitwisecook/tcl-lsp/issues/3644) | Closed, completed 2026-12-30 | — | W210 false positive: `[info exists x]` does not guard a read in a file with a computed `proc` name |
| [#3645](https://github.com/bitwisecook/tcl-lsp/issues/3645) | Closed, completed 2026-12-30 | — | The first "wrong # args" error in the standalone runtime takes about 40 ms (2.2.8) |
| [#3647](https://github.com/bitwisecook/tcl-lsp/issues/3647) | Closed, completed 2026-12-30 | — | The standalone runtime does not find timerate on Tcl 8.6 (2.2.8) |
| [#3649](https://github.com/bitwisecook/tcl-lsp/issues/3649) | Closed, completed 2026-12-30 | — | References of a procedure list the imports and imported calls of an earlier procedure of the same name |
| [#3650](https://github.com/bitwisecook/tcl-lsp/issues/3650) | Closed, completed 2026-12-30 | — | `file copy` of a directory or a read-only file fails on Windows (2.2.8) |
| [#3651](https://github.com/bitwisecook/tcl-lsp/issues/3651) | Closed, completed 2026-12-30 | — | W210 false positive: a command inside `[…]` or `catch` that a namespace redefines or renames is read as the builtin |
| [#3653](https://github.com/bitwisecook/tcl-lsp/issues/3653) | Closed, completed 2026-12-30 | — | Standalone runtime: the faults of #3461, #3483, #3485, #3486, #3487 and #3626 remain after TclVM is fixed (2.2.8) |
| [#3654](https://github.com/bitwisecook/tcl-lsp/issues/3654) | Closed, completed 2026-12-30 | — | `tcl opt` changes `$a in $a >= 3`: the parser binds `in` and `ni` tighter than Tcl does |
| [#3655](https://github.com/bitwisecook/tcl-lsp/issues/3655) | Closed, completed 2026-12-30 | — | `tcl opt` removes `~~` from a floating-point number, which hides the error |
| [#3656](https://github.com/bitwisecook/tcl-lsp/issues/3656) | Closed, completed 2026-12-30 | — | W210 false positive: `set r [list $r]` after a `dict with` on a dictionary with unknown keys |
| [#3657](https://github.com/bitwisecook/tcl-lsp/issues/3657) | Closed, completed 2026-12-30 | — | Nested command substitutions and files of many small procedures are slow to analyse |
| [#3659](https://github.com/bitwisecook/tcl-lsp/issues/3659) | Open | 11 | `info frame` lines are too low after a backslash-newline in a body (both runtimes) |
| [#3660](https://github.com/bitwisecook/tcl-lsp/issues/3660) | Closed, completed 2026-12-30 | — | `tcl minify --compact` renames a variable that a Tcllib command receives by name (`cmdline::getopt argv …`) (2.2.8) |
| [#3662](https://github.com/bitwisecook/tcl-lsp/issues/3662) | Closed, completed 2026-12-30 | — | W123 lost for a procedure that a factory's `proc` never creates (`proc $name {} [return x]`) |
| [#3663](https://github.com/bitwisecook/tcl-lsp/issues/3663) | Closed, completed 2026-12-30 | — | W210 false positive: `$errorInfo` or `$errorCode` read at the top level after `catch` caught an error |
| [#3664](https://github.com/bitwisecook/tcl-lsp/issues/3664) | Closed, completed 2026-12-30 | — | Standalone runtime: a script that changes the dictionary or list being walked uses freed memory and aborts (2.2.8) |
| [#3665](https://github.com/bitwisecook/tcl-lsp/issues/3665) | Closed, completed 2026-12-30 | — | tclvm: a command name in braces is substituted, `{foo$a} 1` reads the variable `a` (2.2.8) |
| [#3666](https://github.com/bitwisecook/tcl-lsp/issues/3666) | Closed, completed 2026-12-30 | — | tcl opt prints a grouped constant in a choice without its parentheses, so `5.` becomes `5.0` |
| [#3667](https://github.com/bitwisecook/tcl-lsp/issues/3667) | Closed, completed 2026-12-30 | — | Miscompile: a global that a procedure writes through the text of its argument (`expr $c`, `subst $c`) keeps its old value (2.2.8) |
| [#3668](https://github.com/bitwisecook/tcl-lsp/issues/3668) | Closed, completed 2026-12-30 | — | Miscompile: a store that a followed script reads (`eval $s`, `lsort -command`) is deleted |
| [#3669](https://github.com/bitwisecook/tcl-lsp/issues/3669) | Closed, completed 2026-12-31 | — | No E002/E003 for a script written as one word or with `list` inside brackets (`puts [eval g]`) |
| [#3670](https://github.com/bitwisecook/tcl-lsp/issues/3670) | Closed, completed 2026-12-30 | — | Miscompile: `tcl opt` misses what a trace callback written as an `apply` lambda writes in the frame that fires it |
| [#3671](https://github.com/bitwisecook/tcl-lsp/issues/3671) | Closed, completed 2026-12-30 | — | False "Too few arguments" and "Too many arguments" for Tcllib commands: 169 registry entries differ from the procedures |
| [#3672](https://github.com/bitwisecook/tcl-lsp/issues/3672) | Closed, completed 2026-12-30 | — | Miscompile: `tcl opt` misses a variable that a trace callback names through the words `trace` appends |
| [#3673](https://github.com/bitwisecook/tcl-lsp/issues/3673) | Open | 02 | W210 misses a read after `if {[catch {…}]} {puts bad}` when the caught script fails before its write |
| [#3675](https://github.com/bitwisecook/tcl-lsp/issues/3675) | Open | 03 | Miscompile: a store is deleted when its name reaches a package command in a variable (`htmlparse::parse -incvar $which`) |
| [#3677](https://github.com/bitwisecook/tcl-lsp/issues/3677) | Open | 02 | W210: three reads missed (late `upvar`, `unset` of the linked global, `dict with` a missing variable), and one false after `time {time {…}}` |
| [#3678](https://github.com/bitwisecook/tcl-lsp/issues/3678) | Closed, completed 2026-12-30 | — | O100 in the condition of an inner `?:` changes the spelling of a grouped number (2.2.8) |
| [#3680](https://github.com/bitwisecook/tcl-lsp/issues/3680) | Closed, duplicate 2026-12-30 | — | `tcl diag` and `tcl opt` panic on a braced body with more text behind it at the end of the file |
| [#3681](https://github.com/bitwisecook/tcl-lsp/issues/3681) | Closed, completed 2026-12-30 | — | Miscompile: `tcl opt` misses a write in text that a procedure evaluates when a trace calls it |
| [#3682](https://github.com/bitwisecook/tcl-lsp/issues/3682) | Closed, completed 2026-12-30 | — | O110 drops `+ 0` from a variable that holds `true`, and the error with it (2.2.8) |
| [#3683](https://github.com/bitwisecook/tcl-lsp/issues/3683) | Closed, completed 2026-12-30 | — | `tcl diag` and `tcl opt` panic in `token_text_in` on an unmatched brace (2.2.8) |
| [#3684](https://github.com/bitwisecook/tcl-lsp/issues/3684) | Closed, completed 2026-12-30 | — | Miscompile: a store is deleted that the text evaluated by an applied lambda reads (`apply {{c} {expr $c}} {[uplevel 1 …]}`) (2.2.8) |
| [#3685](https://github.com/bitwisecook/tcl-lsp/issues/3685) | Closed, completed 2026-12-30 | — | tclvm: `global` with a qualified name fails or makes no local variable |
| [#3686](https://github.com/bitwisecook/tcl-lsp/issues/3686) | Closed, completed 2026-12-30 | — | Miscompile: the variable that a `catch` writes inside `catch {eval {…}}` keeps its old value (2.2.8) |
| [#3688](https://github.com/bitwisecook/tcl-lsp/issues/3688) | Open | 04 | T100 and T101 false positives that remain after the 2.2.8 taint work: socket handles, checked integers, an `argv` parameter |
| [#3689](https://github.com/bitwisecook/tcl-lsp/issues/3689) | Open | 04 | T100 false negatives: `append` and `lappend` results, scripts in variables, `uplevel #0`, run-time names and `socket -server` callbacks |
| [#3691](https://github.com/bitwisecook/tcl-lsp/issues/3691) | Closed, completed 2026-12-30 | — | `tcl opt` changes the spelling of a number in parentheses in a nested `?:` (2.2.8) |
| [#3692](https://github.com/bitwisecook/tcl-lsp/issues/3692) | Closed, completed 2026-12-31 | — | Rename of a procedure, namespace or variable misses uses and breaks the program (13 causes) |
| [#3694](https://github.com/bitwisecook/tcl-lsp/issues/3694) | Closed, completed 2026-12-30 | — | Runtimes: nine tests of Tcl 9.0.5 `namespace.test` fail (a delete trace removes all global commands, `info commands` ignores the namespace path) |
| [#3699](https://github.com/bitwisecook/tcl-lsp/issues/3699) | Closed, completed 2026-12-30 | — | `tcl diag` never finishes on a small recursive procedure (taint analysis does not settle) (2.2.8) |
| [#3701](https://github.com/bitwisecook/tcl-lsp/issues/3701) | Open | 12 | On Windows, `tclvm` reads paths as Unix does and reports `tcl_platform(platform)` as `unix` |
| [#3702](https://github.com/bitwisecook/tcl-lsp/issues/3702) | Closed, completed 2026-12-31 | — | Quick fix "Wrap code block in braces" leaves a stray quote or changes what a quoted script does (W105) (2.2.8) |
| [#3703](https://github.com/bitwisecook/tcl-lsp/issues/3703) | Closed, completed 2026-12-31 | — | Quick fix "Rewrite to `eval [list …]`" breaks a script of several commands or with nested quotes (W101) (2.2.8) |
| [#3704](https://github.com/bitwisecook/tcl-lsp/issues/3704) | Closed, completed 2026-12-31 | — | Quick fix for a typographic quote leaves a line that does not parse (W108) (2.2.8) |
| [#3705](https://github.com/bitwisecook/tcl-lsp/issues/3705) | Closed, completed 2026-12-31 | — | "Suppress … with a noqa comment" inserts the comment inside a continued command or a string (2.2.8) |
| [#3706](https://github.com/bitwisecook/tcl-lsp/issues/3706) | Closed, completed 2026-12-31 | — | "Extract to data-group" is offered in plain Tcl files and writes `class match` there (2.2.8) |
| [#3707](https://github.com/bitwisecook/tcl-lsp/issues/3707) | Closed, completed 2026-12-31 | — | "Convert to switch" writes a broken list for a value with spaces in braces (`$x eq {a b}`) (2.2.8) |
| [#3708](https://github.com/bitwisecook/tcl-lsp/issues/3708) | Closed, completed 2026-12-31 | — | "Inline variable" deletes a variable that is still used by its name or from another frame (2.2.8) |
| [#3709](https://github.com/bitwisecook/tcl-lsp/issues/3709) | Closed, completed 2026-12-31 | — | "Extract selection into proc" changes the result: arrays, `args`, a global link, a variable handed over by name, multi-line values (2.2.8) |
| [#3710](https://github.com/bitwisecook/tcl-lsp/issues/3710) | Closed, completed 2026-12-31 | — | "Apply De Morgan's law" ignores precedence: `!($a && $b \|\| $c)` becomes `!$a \|\| !$b \|\| $c` (2.2.8) |
| [#3711](https://github.com/bitwisecook/tcl-lsp/issues/3711) | Closed, completed 2026-12-31 | — | Quick fix "Add catch result variable(s)" overwrites a variable called `result` or `options` (W302) (2.2.8) |
| [#3712](https://github.com/bitwisecook/tcl-lsp/issues/3712) | Closed, completed 2026-12-31 | — | "Extract into variable" inserts `set result …` between the clauses of a `switch` (2.2.8) |
| [#3713](https://github.com/bitwisecook/tcl-lsp/issues/3713) | Closed, completed 2026-12-31 | — | "Inline proc" moves a call to a command of another namespace (2.2.8) |
| [#3714](https://github.com/bitwisecook/tcl-lsp/issues/3714) | Closed, completed 2026-12-31 | — | Quick fix for an unbraced expression changes it: `expr "abs(-2)" + 1`, `expr "1 + 1" * $x`, `expr \$x*2` (W100, "Brace expr") |
| [#3715](https://github.com/bitwisecook/tcl-lsp/issues/3715) | Closed, completed 2026-12-31 | — | W304 asks for `--` where the release has no such option: `vwait -- $v` fails before Tcl 9.0 |
| [#3716](https://github.com/bitwisecook/tcl-lsp/issues/3716) | Closed, completed 2026-12-31 | — | W210 false positive: a variable set by an `upvar` helper, in a file with a deferred script that calls an unknown command (`after 2000 {foo 1}`) |
| [#3718](https://github.com/bitwisecook/tcl-lsp/issues/3718) | Open | 02 | Miscompile: `tcl opt` drops the braces of a variable name that holds a `$` (`set {a$b} [expr {1+2}]`) |
| [#3719](https://github.com/bitwisecook/tcl-lsp/issues/3719) | Closed, completed 2026-12-31 | — | Standalone runtime: a link to an element ignores the array default, and `array default` accepts an element name |
| [#3720](https://github.com/bitwisecook/tcl-lsp/issues/3720) | Closed, completed 2026-12-31 | — | Miscompile: `tcl opt` deletes a store that a lambda kept in a variable reads through `upvar` (`apply $::lam $nm`) |
| [#3721](https://github.com/bitwisecook/tcl-lsp/issues/3721) | Closed, completed 2026-12-31 | — | `tcl minify --compact` renames a variable that an evaluated script in a variable reads through `upvar` (`set s {upvar 1 $nm v; …}; eval $s`) |
| [#3722](https://github.com/bitwisecook/tcl-lsp/issues/3722) | Open | 08 | `tcl format`: `enforceBracedExpr` braces an expression whose variable holds an operator or a whole expression (`expr $a $op 2`) |
| [#3724](https://github.com/bitwisecook/tcl-lsp/issues/3724) | Closed, completed 2026-12-31 | — | W210 false positive: a variable that a script given to `catch $script` or `subst $text` sets |
| [#3726](https://github.com/bitwisecook/tcl-lsp/issues/3726) | Closed, completed 2026-12-31 | — | `tcl opt` takes seconds on a procedure that calls itself several times with growing arguments |
| [#3728](https://github.com/bitwisecook/tcl-lsp/issues/3728) | Closed, completed 2026-12-31 | — | TclVM: `eval [list if 1 $x]` runs a script whose last quote or bracket is not closed |
| [#3729](https://github.com/bitwisecook/tcl-lsp/issues/3729) | Closed, completed 2026-12-31 | — | False W210 after a caught global script that always sets the variable |
| [#3730](https://github.com/bitwisecook/tcl-lsp/issues/3730) | Closed, completed 2026-12-31 | — | Runtimes: a link to an element of a scalar is accepted or misreported |
| [#3731](https://github.com/bitwisecook/tcl-lsp/issues/3731) | Open | TclOO | Rename refuses names that it could rename (in Tcllib 122 of 292 TclOO and snit places are refused, and 40 of 352 ordinary ones without need) |
| [#3734](https://github.com/bitwisecook/tcl-lsp/issues/3734) | Closed, completed 2026-12-31 | — | W210 false positives: `[set [pick a]]`, a caught error read in a `switch -glob` arm, and `snit::macro` parameters |
| [#3735](https://github.com/bitwisecook/tcl-lsp/issues/3735) | Closed, completed 2026-12-31 | — | "Inline variable" and "Extract selection into proc" miss variables that are set without being named (`dict with d {}`, `uplevel 0 {set t 2}`) |
| [#3736](https://github.com/bitwisecook/tcl-lsp/issues/3736) | Closed, completed 2026-12-31 | — | Taint false positives in tcltest files: text in braces with `[read …]`, and `-cleanup` after another test's variable (2.2.8) |
| [#3738](https://github.com/bitwisecook/tcl-lsp/issues/3738) | Closed, completed 2026-12-31 | — | `tclvm`: `clock format`, `scan` and `add` fail with the library of Tcl 8.5 (2.2.8) |
| [#3739](https://github.com/bitwisecook/tcl-lsp/issues/3739) | Open | 02 | Spec packs: let a command declare a file-wide constant that procedures read without `global` (false W210) |
| [#3740](https://github.com/bitwisecook/tcl-lsp/issues/3740) | Open | 04 | T100 is reported twice for an array element that a procedure taints |
| [#3741](https://github.com/bitwisecook/tcl-lsp/issues/3741) | Open | 08 | `tcl format` moves a trailing `;#` comment below its command, onto the next one |
| [#3742](https://github.com/bitwisecook/tcl-lsp/issues/3742) | Open | 08 | Formatter: a setting to keep columns aligned by hand |
| [#3743](https://github.com/bitwisecook/tcl-lsp/issues/3743) | Open | 02 | W210 is lost after `catch [list cmd …]` when cmd runs its argument in the caller, or is computed |
| [#3744](https://github.com/bitwisecook/tcl-lsp/issues/3744) | Open | 08 | tcl opt moves an assignment into a switch body that is a pattern list when the string holds an option |
| [#3745](https://github.com/bitwisecook/tcl-lsp/issues/3745) | Open | 14 | Rename changes a program without a refusal in rare forms: a variable named only by values, `app::$f`, an object whose class changes through a computed word, a class behind an alias |
| [#3746](https://github.com/bitwisecook/tcl-lsp/issues/3746) | Open | 02 | False W210: unknown command in a `while {[command]}` body, and `info exists` beside `interp delete` |
| [#3747](https://github.com/bitwisecook/tcl-lsp/issues/3747) | Open | 04 | No taint warning for input that a script reads into a variable of another interpreter |
| [#3749](https://github.com/bitwisecook/tcl-lsp/issues/3749) | Open | 02 | W123 depends on which Tcl library is installed on the machine |
| [#3750](https://github.com/bitwisecook/tcl-lsp/issues/3750) | Open | 16 | Runtimes: a body with a parse fault: `subst` skips the commands before it, 8.4 runs them, `errorInfo` lacks a frame |
| [#3751](https://github.com/bitwisecook/tcl-lsp/issues/3751) | Open | 03 | `tcl opt` on Tcl 8.4: an integer past 64 bits, an `Inf` default or `08` gains or loses an error |
| [#3752](https://github.com/bitwisecook/tcl-lsp/issues/3752) | Open | 14 | No report for some class mistakes: classvariable, destroyed objects, properties, argument counts, callback |
| [#3754](https://github.com/bitwisecook/tcl-lsp/issues/3754) | Open | 14 | W308 reports a method that a sourced file, an alias or a computed class name adds |
| [#3755](https://github.com/bitwisecook/tcl-lsp/issues/3755) | Open | 06 | Rename does not know which files belong together: a separate script is edited too, and computed `source`, `eval`, child interpreters and `pkgIndex.tcl` are not seen |
| [#3756](https://github.com/bitwisecook/tcl-lsp/issues/3756) | Closed, completed 2026-12-31 | — | Completion never ends and kills the server after `\;` or a `;` in a brace attached to a word (2.2.8) |
| [#3757](https://github.com/bitwisecook/tcl-lsp/issues/3757) | Open | 14 | `tcl diag` and `tcl opt` panic in the lexer: an unclosed `[` and a no-break space after `{` |
| [#3758](https://github.com/bitwisecook/tcl-lsp/issues/3758) | Open | 06 | Renaming a method takes minutes in a very large workspace |
| [#3759](https://github.com/bitwisecook/tcl-lsp/issues/3759) | Open | 06 | Closing a diff view puts its old text into requests for a moment |
| [#3760](https://github.com/bitwisecook/tcl-lsp/issues/3760) | Open | 14 | W315 misses a circular class graph when two superclasses share a parent |
| [#3761](https://github.com/bitwisecook/tcl-lsp/issues/3761) | Open | 06 | Language server: in a large folder an edit, and every hover after it, waits until the whole project has been read |
| [#3762](https://github.com/bitwisecook/tcl-lsp/issues/3762) | Open | 06 | A cancelled rename can leave the warnings of another open file out of date |
| [#3763](https://github.com/bitwisecook/tcl-lsp/issues/3763) | Open | 06 | A rename can miss a call in a closed file that another program just changed |
| [#3764](https://github.com/bitwisecook/tcl-lsp/issues/3764) | Open | 06 | Find references can mark a wrong place when the file changes during the request |
| [#3767](https://github.com/bitwisecook/tcl-lsp/issues/3767) | Open | 06 | Go to definition: deletemethod, renamemethod in another file, and a class method beside an oo::define |
| [#3768](https://github.com/bitwisecook/tcl-lsp/issues/3768) | Open | 06 | Rename: the same rename is sometimes made and sometimes refused, from one server start to the next |
| [#3769](https://github.com/bitwisecook/tcl-lsp/issues/3769) | Open | 12 | `tclvm`: with the library of Tcl 8.6, calling `::tcl::clock::format` directly fails and breaks `clock` |
| [#3770](https://github.com/bitwisecook/tcl-lsp/issues/3770) | Closed, completed 2026-12-31 | — | (2.2.8) W210 false positive: a variable that `scan`, `binary scan` or `regexp` sets and a later command of the same bracket reads (`[scan $c %c r; set r]`) |
| [#3771](https://github.com/bitwisecook/tcl-lsp/issues/3771) | Open | 04 | False T100 for an imported `makeFile` whose result a procedure reads, and for a value stored later in a `namespace eval` |
| [#3772](https://github.com/bitwisecook/tcl-lsp/issues/3772) | Open | 13 | "Inline proc" and "Extract selection into proc": rare forms that still change the program |
| [#3773](https://github.com/bitwisecook/tcl-lsp/issues/3773) | Open | 04 | `tcl diag` and `tcl opt` double their time with each level of nested `[catch {…}]` |
| [#3774](https://github.com/bitwisecook/tcl-lsp/issues/3774) | Open | 02 | W210 is lost in `return [set q 1; string length $r]`: a read after a command that sets another variable |

<!-- end generated -->
