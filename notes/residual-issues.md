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
| [#3144](https://github.com/bitwisecook/tcl-lsp/issues/3144) | C310 | W210 false positive: test body guarded by a computed constraint (new with #3113) |
| [#3145](https://github.com/bitwisecook/tcl-lsp/issues/3145) | C311 | W210 false positive on eager words of the second and later test in a block (#3102 partial) |
| [#3146](https://github.com/bitwisecook/tcl-lsp/issues/3146) | C312 | W210: settled LSP reports cross-test reads inside a proc that the CLI clears |
| [#3147](https://github.com/bitwisecook/tcl-lsp/issues/3147) | C313 | W210 false negative: glob-imported tcltest helpers silence later reads in tests (older) |
| [#3148](https://github.com/bitwisecook/tcl-lsp/issues/3148) | C314 | W210 false positive: #3098 setters called inside catch/if/foreach/switch or via apply (older) |
| [#3152](https://github.com/bitwisecook/tcl-lsp/issues/3152) | C315 | W210 false negative: reads next to an array-element by-name writer (lost since #3092/#3130) |
| [#3153](https://github.com/bitwisecook/tcl-lsp/issues/3153) | C316 | W210 false positive: regexp-bound while variable when the file has interp alias, trace or ensemble create (#3092/#3130) |
| [#3154](https://github.com/bitwisecook/tcl-lsp/issues/3154) | C317 | W210 false positive: foreach ... break binders after regexp -indices in a while condition (new with #3092) |
| [#3155](https://github.com/bitwisecook/tcl-lsp/issues/3155) | C318 | S100/S102 still fire for non-empty literal, copied and dict accumulators (#940 neighbours) (older) |
| [#3083](https://github.com/bitwisecook/tcl-lsp/issues/3083) | C271 | W210 counts `info exists` as a read when it is nested inside another substitution |
| [#3084](https://github.com/bitwisecook/tcl-lsp/issues/3084) | C272 | False W210 after a caller-binding `upvar` helper called inside `catch` (#3075 regression) |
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
| [#2958](https://github.com/bitwisecook/tcl-lsp/issues/2958) | C216, C37, C128, C132 | Match catch and list bytecode specialisation in value and statement positions |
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
| [#3009](https://github.com/bitwisecook/tcl-lsp/issues/3009) | C126, C127, C129, C130, C131, C133, C166, C26 | Recheck bytecode layout, command markers and replay against C Tcl |
| [#3010](https://github.com/bitwisecook/tcl-lsp/issues/3010) | C141, C149, C179 | Preserve native iRules expression and cross-event call semantics |
| [#3011](https://github.com/bitwisecook/tcl-lsp/issues/3011) | C144, C145 | Recheck runtime numeric and list value conversions in Tcl commands |
| [#3012](https://github.com/bitwisecook/tcl-lsp/issues/3012) | C148 | Derive Tcltest namespace exports from the shipped package surface |
| [#3013](https://github.com/bitwisecook/tcl-lsp/issues/3013) | C150, C151, C169, C190, C232 | Match qualified and linked variable cell behaviour in the runtimes |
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
| [#2984](https://github.com/bitwisecook/tcl-lsp/issues/2984) | P51, C89 | Reuse parsed compiled try handler information |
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
