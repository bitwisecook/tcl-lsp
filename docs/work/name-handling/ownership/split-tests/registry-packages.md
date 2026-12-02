# Registry 264 candidate packages

**Registry P1 update:** commit `3f105947a` moved the catalogue install path and registry integration targets and removed the process-wide test fallback. The package counts and paths below are pre-P1 candidates, not a current census. See [P1 reconciliation](registry-p1-reconciliation.md) before using them.


In the pre-P1 package snapshot, 2,354 tests were inventoried. Of those, 2,259 were in 510 candidate packages and 95 were outside them. The per-test ledger contains 2,358 historical census entries. See the [P4](registry-p4-delta.tsv) and [P5](registry-p5-delta.tsv) location deltas for landed tests and one new P4 catalogue check. Use the execution-group IDs in that ledger for current counts. Execution packages are summarised below. Membership does not establish that fixture migration, surface closure or public rewrites have been verified.

### Execution packages

The per-test execution-group field carries at most one of the following package IDs. Existing smaller fixture cohorts remain useful for splitting a package across test processes. Rows marked landed and rows with explicit alternative destinations are outside the new REG1 additions.

| Package | Counts | Proposed harness and fixture |
|---|---:|---|
| R264-CORE1 | 507 (482 a, 24 b, 1 b?) | Core unit and doctest fixtures plus no-install integration. Includes all 350 G1 rows and 157 additional cases with an exact registry-core owner path and a no-install entry. Use registry-it for the external tests, and keep private owner fixtures local. |
| R264-REG1 | 477 (440 a, 37 b) | Registry-it. Reuse recorded harness modules, and isolate each named install from the full shipped fixture. Includes G11–G13 and the single-destination public candidates from G3 and other rows. |
| R264-TCL1 | 481 (352 a, 123 b, 6 b?) | Tcl surface owner units and tcl-dialect-tcl-it. Includes G2/G4 and single-destination public or public-rewrite rows with explicit Tcl surface paths. |
| R264-CAT1 | 50 (46 a, 4 b) | Catalogue tests at their exact recorded test paths. Keep separate binaries for different process-wide installs. |

The added rows have a single recorded integration test path and category a or b. Existing case-specific fixture and public-export conditions still apply. REG1 adds 89 registry-it rows and TCL1 adds 43 Tcl integration rows. CAT1 groups 50 catalogue-only rows. Smaller G cohorts remain listed below and no existing execution-group membership was replaced.

The 157 added CORE1 rows comprise 118 inline unit candidates and 39 core public test candidates. Their registered install choices record no install. Preserve the test-local fixture and any compiled profile assumptions. Later native-model or value-transfer ownership changes remain item-117a/b cross-references.

Keep each test’s recorded minimum surface or shipped-catalogue setup. Tests with different installed surface lists need distinct processes. Pending fixture, visibility and baseline checks remain in the source rows.

Proposed execution grouping R264-G1 combines 350 registry-core no-install unit/doctest/integration candidates (338 a, 11 b, 1 b?) from P4, P5, P8, P12, P23, P55, P63, P96, P100, P127, P132, P133, P143, P152, P159, P162, P168, P171, P175, P179, P220, P231, P237, P239, P241, P254, P260, P272, P273, P280, P282, P286, P302, P305, P344, P354, P410, P425 and P475, plus two generic-query cases, five invocation-word cases, 13 environment-registration cases eight public pack-hook cases six public state-transition cases three declared-transfer cases and one Tcl alias-projection case. Hook cases retain thread isolation and reset fixtures. Registration cases retain their synchronisation and cleanup fixture; unrelated environment mutations can still race and require isolation review. Each retains its source target; verify fixture parity, exports and overlaps. R264-G2 groups 146 Tcl-surface no-install unit candidates (39 a, 101 b, 6 b?), pending public descriptor rewrites, surface exports and fixture parity. R264-G3 groups 95 public registry-it candidates using installed fixtures; retain each test’s recorded context and helper requirements. Targets, fixture parity and split exports remain unverified. R264-G4 groups 229 installed Tcl-surface candidates, including ten Tcl 9.1 cases with one optional native oracle and ten Tcl string fold/abbreviation cases; retain the current SHIPPED setup until a Tcl-only closure is verified. R264-G5 groups 20 installed Tk-surface candidates in `tcl-lib-tk-it`: four oracle-fixture/table tests, eight widget descriptor/lifecycle tests, one teardown test, three callback-role tests and four callback timing/taint tests. The last four retain the existing Tcl/Tk profile and ambient tcltest and bibtex fixture inputs. Preserve release tables, ambient Tk contexts and public descriptor identity. R264-G6 groups 16 installed tcltest-surface descriptor and lifecycle candidates in `tcl-lib-tcltest-it`; narrower package installation is unverified. R264-G7 groups 33 installed iRules-surface command, event and taint-descriptor candidates in `tcl-lib-irules-it`; event APIs remain core until item 304 and narrower installation is unverified. R264-G8 groups four installed SpecTcl-surface grammar/role candidates in `tcl-lib-spectcl-it`; narrower context installation is unverified. R264-G9’s two Expect flag tests landed together in the registry-it Expect module with shipped installation. The loader and three other shipped/Expect observations are reconciled in the [P5 location delta](registry-p5-delta.tsv). Remaining cohorts are ungrouped.

These are candidate cohorts, not approved mechanical moves. The [per-test inventory](../split-tests-registry-264-tests.tsv) records exact membership, observations, installation requirements and remaining risks.

- R264-P1 has 16 Tcl clause-resolver tests.
- R264-P2 has 62 argument-role tests.
- R264-P3 has 10 no-install reference-scanner unit candidates.
- R264-P4 has 12 no-install abbreviation unit candidates.
- R264-P5 has 15 no-install arity unit candidates.
- R264-P6 has 17 no-install native-result unit candidates.
- R264-P7 has 12 no-install iRules event-table unit candidates; scanner tests remain separate.
- R264-P8 has 21 no-install context unit candidates; the installed Jim inheritance case remains separate.
- R264-P9 has 4 installed Tk option-table integration candidates; fixture paths and a narrower install remain unverified.
- R264-P10 has 14 no-install native instruction-plan unit candidates; retain the concat expansion fixture, and revisit ownership with 117a.
- R264-P11 has 14 no-install declaration unit candidates (13 a, 1 public rewrite).
- R264-P12 has 22 no-install ConstOps unit candidates, retaining detached contexts and explicit budgets.
- R264-P13 has 4 no-install HTTP descriptor unit candidates, pending a public aggregate rewrite and export verification.
- R264-P14 has 5 no-install Tcl dict owner-unit candidates (4 public rewrites, 1 private hover-table invariant unresolved).
- R264-P15 has 16 no-install state-transition unit candidates (14 a, 2 private-helper observations unresolved); verify the live environment fixture.
- R264-P16 has 13 no-install intrinsic unit candidates (12 a, 1 public hash rewrite using the existing sha2 dependency); future 117a ownership remains to verify.
- R264-P17 has 37 no-install TclOO grammar unit candidates (36 a, 1 public rewrite); fixture and module layout need verification.
- R264-P18 has 27 no-install Tcl if clause unit candidates, all requiring the recorded public descriptor and shape rewrites.
- R264-P19 has 39 shipped-install invocation integration candidates; three also load iRules and narrower surface closure needs verification.
- R264-P20 has 12 no-install Tk descriptor unit candidates; the extracted module layout remains provisional.
- R264-P21 has 15 no-install Tcl format candidates requiring public const-fold callback rewrites; aggregate export remains unverified.
- R264-P22 has 15 installed Tcl command return-type integration candidates; a narrower Tcl-only fixture needs parity verification.
- R264-P23 has 26 no-install core source-detection candidates; global registration and package/catalogue cases remain separate.
- R264-P24 has 7 installed Tk callback integration candidates; retain the shared fixture and verify a narrower Tcl/Tk installation.
- R264-P25 has 2 installed Tcl callback timing candidates; the tcllib bibtex case is separately targeted and its harness remains unverified.
- R264-P26 has 12 installed Tcl taint descriptor candidates; no-install direct-spec fixtures and a narrower install remain unverified.
- R264-P27 has 8 installed iRules taint descriptor candidates; no-install direct-spec fixtures and a narrower install remain unverified.
- R264-P28 has 7 installed tcltest descriptor candidates; named-surface fixture parity remains unverified, and C-harness cases remain separate.
- R264-P29 has 12 no-install frame-effect unit candidates; retain synthetic fixtures and verify the native-model boundary.
- R264-P30 has 16 installed iRules command and event candidates; Tcl proc and mixed close subjects remain separate.
- R264-P31 has 11 Tcl-surface dialect-membership integration candidates; the Tcl/Jim case remains separate.
- R264-P32 has 14 no-install pack-hook unit candidates (10 a, 4 unresolved); cache instrumentation and private assertions need review.
- R264-P33 has 54 registry-core value-transfer integration candidates and three mixed-owner holds; SHIPPED fixture and helper parity remain unverified.
- R264-P34 has 13 no-install core environment-registration candidates; preserve global-state isolation and cleanup.
- R264-P35 has 9 installed Tcl trace candidates (7 a, 2 b); public rewrites and a narrower fixture remain unverified.
- R264-P36 has 12 installed Tcl trait-membership candidates; preserve the full projected-context control and verify a narrower fixture.
- R264-P37 has 21 installed core invocation-facts candidates; preserve cross-surface controls and verify fixture exports and minimal closure.
- R264-P38 has 12 installed core invocation-role candidates; preserve local helpers and verify the Tcl/Jim closure.
- R264-P39 has 17 installed trait-query candidates; the registry-wide allow-list equality remains separate.
- R264-P40 has 10 installed core invocation-effects candidates; retain synthetic descriptors and Tcl/Jim controls.
- R264-P41 has 6 installed iRules registry candidates; preserve event and profile fixtures.
- R264-P42 has 10 installed core source-option candidates; retain the Tk control and verify fixture exports and closure.
- R264-P43 has 10 installed Tcl 9.1 dialect candidates; preserve release controls and the optional oracle comparison.
- R264-P44 has 11 installed core completion-route candidates; retain the route helper and Tcl/Jim/F5 controls.
- R264-P45 has 11 installed core option-effect candidates; preserve selected Tcl descriptors and profile controls.
- R264-P46 has 12 installed core evaluation-context candidates; preserve Tcl and synthetic fixtures and verify exports.
- R264-P47 has 11 installed private-namespace classifier candidates; retain local helper and Tcl/Jim controls.
- R264-P48 has 29 installed Tcl native-registration candidates (28 a, 1 b); 117a ownership, fixtures and narrower closure remain unverified.
- R264-P49 has 11 installed runtime-expression candidates; retain profile/table fixtures and verify future ownership.
- R264-P50 has 2 shipped catalogue own-test candidates; preserve the full catalogue universe and exact count/hover observations.
- R264-P51 has 9 installed core variable-projection candidates; preserve Tk and default-registry controls.
- R264-P52 has 15 shipped catalogue profile candidates; retain the full assembled fixture and named profile controls.
- R264-P53 has 8 installed stamp-window candidates; a standalone no-install descriptor test remains separate, with 117a ownership unverified.
- R264-P54 has 9 installed logical-frame/source-role candidates; preserve local helpers and verify external fixture portability.
- R264-P55 has 10 no-install core lifecycle unit candidates; retain local fixtures.
- R264-P56 has 7 installed tcltest lifecycle candidates; retain local helpers and verify a narrower fixture.
- R264-P57 has 10 installed effective-semantics candidates; preserve cache assertions and cross-surface controls pending instrumentation review.
- R264-P58 has 8 installed selected-script-timing candidates; preserve Tcl/Jim contexts and callback controls.
- R264-P59 has 9 installed native-registration candidates; the private cache case remains separate and 117a ownership is unverified.
- R264-G35 supersedes the eight SslicTcl P60 catalogue candidates and the one P467 grammar case. Two installed registry profile checks stay in registry-it. Six authored cases have proposed direct fixtures through the public surface descriptor export or a local registry constructed from only that surface. The mixed grammar projection stays held until its authored and registry assertions can be separated while preserving their agreement. Counts are 2 a, 5 b and 2 b?. The future fixture and grammar exports still require verification.
- R264-P61 has 4 installed Tcl namespace descriptor candidates; uniqueness and cross-crate parity cases remain separate.
- R264-P62 has 7 installed Tcl string descriptor/fold candidates; preserve Jim/release controls and verify fixture portability.
- R264-P63 has 9 no-install environment-ingress candidates using compiled data.
- R264-P64 has 3 installed environment-ingress candidates; profile and overlay fixtures remain unverified.
- R264-P65 has 7 installed runtime-context candidates; preserve memo and overlay controls and verify fixture portability.
- R264-P66 has 7 installed model-assembly candidates (5 a, 1 b, 1 b?); the profile-wide hint sweep remains a separate catalogue candidate.
- R264-P67 has 8 Tcl namespace surface rewrite candidates; public aggregate access and no-install closure remain unverified.
- R264-P68 has 2 synthetic pack and ambient registry API candidates; installed setup remains unverified.
- R264-P69 has 3 installed Tcl registration descriptor candidates; named fixture closure remains unverified.
- R264-P70 has 1 installed iRules descriptor candidate; named fixture closure remains unverified.
- R264-P71 has 4 installed registry loader candidates with explicit iRules, iApps or Expect surface fixtures; preserve each load and idempotence assertion.
- R264-P72 has 7 no-install representation contract candidates; compiled dialect environment data needs no installation, but public exports and item 117a dependencies remain unverified.
- R264-P73 has 1 installed numeric conversion representation candidate; preserve the release-specific contexts, math function and item 117a review.
- R264-P74 has 7 installed source-operand projection candidates using Tcl fixtures; preserve old-profile/new-store controls and verify public context exports and dependency direction.
- R264-P75 has 16 no-install core value-transfer API candidates across six existing integration files; preserve compiled environment controls and verify fixture portability and the item 117b boundary.
- R264-P76 has 7 installed logical alias and source projection candidates; preserve descriptor replacement, Jim controls and unknown layouts while verifying public fixtures.
- R264-P77 has 11 no-install surface declaration API candidates; compiled environment inputs require no command-surface installation.
- R264-P78 has 8 installed source-script projection candidates (7 a, 1 b?); preserve Tcl/Tk fixtures and the private-selection test’s owner-local alternative until an equivalent public selection is proved.
- R264-P79 has 7 installed source-navigation projection candidates; preserve Tcl, F5 and synthetic descriptor controls and verify public context fixtures.
- R264-P80 has 13 no-install native dictionary compiler candidates; 2 use compiled environment data, and item 117a ownership remains unresolved.
- R264-P81 has 6 installed case-body projection candidates; preserve Tcl, F5 and synthetic descriptor controls while verifying public fixtures.
- R264-P82 has 6 installed case-clause projection candidates; preserve Tcl, Jim, F5 and old-profile/new-store controls and the recorded baseline failure.
- R264-P83 has 7 no-install public package-version API candidates using literal Version and VersionReq inputs.
- R264-P84 has 5 installed registry lookup and provider projection candidates; preserve named cross-surface and synthetic controls.
- R264-P85 has 1 installed Tk descriptor version-gate candidate; a narrower fixture is unverified.
- R264-P86 has 7 no-install BPF event/effect candidates; the future items 458–460 owner API remains unverified.
- R264-P87 has 7 installed registry selection candidates; 3 private-selector comparisons retain owner-local alternatives until public equivalence is proved.
- R264-P88 has 3 installed Tcl descriptor lookup candidates; narrower fixture closure is unverified.
- R264-P89 has 23 no-install dialect detection candidates; compiled environments do not require installation, but process-global pack routing ownership remains open.
- R264-P90 has 6 installed document-surface rewrite candidates; verify public context fixture equivalence, security-floor and argparse coverage.
- R264-P91 has 10 no-install math-function metadata candidates; compiled environments need no surface installation, while item 117a ownership remains unresolved.
- R264-P92 has 8 no-install F5 profile and namespace-table candidates; verify the registry-builder boundary and public table exports before selecting a final harness.
- R264-P93 has 6 installed registry snapshot candidates; preserve Tcl and F5 serialization controls and verify harness exports.
- R264-P94 has 1 installed profile/event graph snapshot candidate; its cold-cache event graph reads the installed F5 command catalogue.
- R264-P95 has 5 installed conditional-expression candidates; preserve profile/native controls and verify the item 117a boundary and public fixture.
- R264-P96 has 5 no-install core argument-role API candidates using local metadata values.
- R264-P97 has 6 Tcllib aggregate catalogue rewrite candidates (b?); current aggregate constructor uses static data, but exhaustive indirect-call and future public fixture checks remain open.
- R264-P98 has 9 no-install Tcl interp transition candidates (8 b, 1 b?); preserve the private Tcl9 spec alternative and the documented Tcl 8.4–9.1 option-scan oracle.
- R264-P99 has 5 installed native list-object method candidates; preserve Tcl/Jim profiles and verify item 117a ownership, public fixture and dependency direction.
- R264-P100 has 6 no-install core stamp-window API candidates using local queries and window metadata.
- R264-P101 has 4 installed cross-surface provider relation candidates; preserve Tcl, Jim, Expect, Tk and F5 contexts.
- R264-P102 has 1 no-install package-hosting relation candidate using compiled environment definitions.
- R264-P103 has 5 no-install binding and package-state API candidates; the proposed integration file does not yet exist.
- R264-P104 has 5 no-install cross-surface grammar candidates; preserve TclOO, snit and itcl controls and verify catalogue fixture exports without reverse edges.
- R264-P105 has 5 installed Tcl body-role candidates; generic-query ownership, public fixture and narrow closure remain open.
- R264-P106 has five no-install public rewrite candidates and one held private rest-arity/undeclared-terminator invariant; the separate installed option-value registry case remains outside.
- R264-P107 has 6 no-install Tcl subst descriptor rewrite candidates; verify the public descriptor export and harness dependency.
- R264-P108 has 2 installed F5 catalogue sweeps; preserve the complete corresponding profile and subcommand universes.
- R264-P109 has 1 installed iRules descriptor version candidate; retain SSL::c3d and persist 21.0/21.1 checks.
- R264-P110 has 4 installed cross-surface library-axis candidates; preserve synthetic rows and named Tcl, Tk and F5 controls.
- R264-P111 has 5 no-install Tcl special-variable surface candidates; cross-dialect assertions remain separate.
- R264-P112 has 4 installed registry loader/cache candidates; preserve unloaded base and explicit layer controls.
- R264-P113–P117 each have 1 installed named surface membership candidate, respectively Tk, iApps, Expect, Tcl source and tcllib report; preserve cross-profile controls.
- R264-P118 has 5 installed Tcl keyword-table candidates; preserve Tcl 8.5/8.6 contexts and verify generic resolver ownership.
- R264-P119 has 5 no-install Tcl channel-option candidates; compiled dialect data needs no surface installation, while public table export remains open.
- R264-P120/G38 groups five category-a full-catalogue provenance tests in `rust/tcl-catalogue/tests/spec_pack_provenance.rs`. Use the catalogue installer and preserve all shipped packs, live profile selection and the unknown-name control. Both crate manifests resolve `/../..` to the repository root. Replay the descriptor source-directory check after relocation. All five passed in the historical fallback-on run and reported `NOT_INSTALLED` in isolated fallback-off runs.
- R264-P121 has 4 installed Tcl clock registration candidates; preserve release and compiler-hook controls and verify public fixtures.
- R264-P122 has 5 installed Tcl differential cell-update candidates; preserve Tcl 8.4–9.1 oracle paths, missing-interpreter skips and host-long controls.
- R264-P123 has 6 no-install TclOO descriptor rewrite candidates (b?); verify the public aggregate fixture and oo::util surface boundary.
- R264-P124 has 7 installed Tcl differential constant-fold candidates; preserve Tcl oracle selection plus F5 and Expect profile controls.
- R264-P125 has 4 no-install TclOO define role-layout rewrite candidates; public resolver exports remain unverified.
- R264-P126 has 1 no-install Tcl string-is oracle candidate; preserve Tcl 8.6/9.0/9.1 interpreter selection and verify helper dependency direction.
- R264-P127 has 4 no-install core knowledge completeness candidates using local surface evidence.
- R264-P128 has 4 installed registry stamp identity candidates; preserve synthetic alias, subcommand and release-window controls.
- R264-P129 has 4 installed expression-surface candidates; preserve Tcl/F5 profile controls and verify item 117a ownership and exports.
- R264-P130 has 5 Tcl regexp descriptor rewrite candidates; no current installation is evidenced, while aggregate exports and indirect fixture calls remain unverified.
- R264-P131 has 4 installed semantic-context candidates; preserve profile identity and concurrent-generation controls.
- R264-P132 has 4 no-install generic option availability candidates using local descriptors.
- R264-P133 has 4 no-install core runtime-backing API candidates using local values.
- R264-P134 has 4 installed interp effect projection candidates; retain Tcl, F5 and Jim controls and verify surface and native-model boundaries.
- R264-P135 has 4 installed invocation argument-count candidates; preserve source/native axes and dynamic/expanded controls.
- R264-P136 has 4 no-install value-transfer answer API candidates using local text and byte values.
- R264-P137 has 4 installed invocation operation-resolution candidates; preserve synthetic completion precedence and unknown controls.
- R264-P138 has 4 no-install native mathop candidates; item 117a ownership and exports remain unverified.
- R264-P139 has 4 installed role-consensus candidates; preserve Tcl/Jim profiles and dynamic/overflow controls.
- R264-P140 has 7 no-install core return-decoder candidates; preserve compiled dialect and independent numeric/grammar premises.
- R264-P141 has 4 installed source-name ownership candidates; preserve Tcl, Jim and F5 controls.
- R264-P142 has 4 no-install Tcl case descriptor rewrite candidates; aggregate fixture portability remains unverified.
- R264-P143 has 4 no-install core taint descriptor candidates using local values.
- R264-P144 has 4 installed taint lookup candidates; preserve Tcl, tcllib and iRules surface controls.
- R264-P145 has 4 no-install Jim info descriptor candidates; compiled environment data requires no command-surface install and public exports remain unverified.
- R264-P146 has five resolved-context candidates. Three Jim inheritance and shadowing tests use a detached Tcl-only registry with the existing synthetic Jim rows and insertion-order controls. The remaining two retain shipped-catalogue fixtures pending exact closure review.
- R264-P147 has 3 no-install Tcl package option-layout rewrites; public resolver exports remain unverified.
- R264-P148 has 4 installed native stock-list candidates; preserve Tcl/Jim and unknown controls and verify item 117a ownership.
- R264-P149 has 3 installed Tcl package descriptor candidates; preserve per-release and callback/selection controls.
- R264-P150 has 5 installed native handler-path candidates; preserve release and negative controls and verify item 117a ownership.
- R264-P151 has 3 no-install object-system profile candidates using local grammar values.
- R264-P152 has 3 no-install core dispatch-stability candidates using local descriptors.
- R264-P153 has 2 installed cross-surface object-model candidates; preserve Tk, TclOO and tcllib controls.
- R264-P154 has 2 no-install cross-surface object-grammar candidates; verify TclOO, snit and itcl exports.
- R264-P155 has 4 installed variable-receiver projection candidates; preserve Tcl/Jim, form and trace controls.
- R264-P156 has 3 no-install Tcl list-fold candidates; adapter extraction path remains unverified.
- R264-P157 has 3 installed catalogue hook parity candidates; preserve full sweep and cross-package controls.
- R264-P158 has 2 installed Tcl hook/descriptor candidates; public fixture and exports need review.
- R264-P159 has 3 no-install core capability API candidates; proposed integration file does not exist yet.
- R264-P160 has 2 installed byte-array classification candidates; preserve named descriptor controls.
- R264-P161 has 1 installed catalogue-wide byte-array parity candidate; preserve the full universe.
- R264-P162 has 3 no-install profile-directive parser candidates using source strings.
- R264-P163 has 1 installed struct::set witness; R264-P164 has 2 installed struct::list witnesses; R264-P165 has 1 cross-owner purity witness.
- R264-P166 has 3 no-install native introspection candidates; compiled dialect data needs no installation and item 117a ownership remains open.
- R264-P167 has 5 installed cross-surface script timing candidates; retain Tcl, Tk, tcltest and bibtex package pins.
- R264-P168 has 3 no-install core version-range candidates using local release values.
- R264-P169 has 3 no-install Tk pathname utility candidates using pure public functions.
- R264-P170 has 5 installed iteration-entry candidates; preserve Tcl/Jim/F5 controls and verify item 117a/117b boundaries.
- R264-P171 has 3 no-install core purity-domain candidates using local descriptors.
- R264-P172 has 4 installed event scanner candidates; R264-P173 has 1 cross-surface definition-body candidate; R264-P174 has 1 iRules event-flow candidate.
- R264-P175 has 3 no-install CommandSpec synopsis candidates using local forms.
- R264-P176 has 4 no-install documentation-example rewrite candidates; carry or recreate the test-local validator without widening visibility.
- R264-P177 has 7 installed SpecTcl surface candidates; preserve full pack, grammar and cross-profile controls.
- R264-P178 has 2 no-install native lookup policy candidates; compiled dialect data requires no command-surface install.
- R264-P179 has 4 no-install core byte-array model candidates using local values.
- R264-P180 has 3 no-install F5 storage policy candidates; item 118 ownership and public exports remain unverified.
- R264-P181 has 3 installed F5-context successful-handler candidates in registry-it; the 117a native-model boundary, public exports and narrower install closure are unverified.
- R264-P182 has 5 installed math lookup candidates in registry-it; native-model ownership and a private protocol equivalent remain unverified.
- R264-P183 has 3 report-surface integration candidates; preserve shipped setup until a narrower closure is verified.
- R264-P184 has 6 TclOO metadata integration candidates; retain ooutil controls and verify the surface fixture.
- R264-P185 is one cross-profile catalogue sweep, retaining the complete profile set.
- R264-P186 has 3 Tcl literal-route differential candidates; retain installed surfaces and optional tclsh witnesses.
- R264-P187 has 5 installed Tcl surface metadata candidates.
- R264-P188 is a generic installed registry assembly candidate.
- R264-P189 is a cross-profile sweep with owner and fixture unverified.
- R264-P190 has 3 installed Tcl capture/destructuring differential candidates; retain optional oracle witnesses.
- R264-P191 has 3 installed Tcl switch/case differential candidates; retain optional tclsh witnesses and verify the named surface closure.
- R264-P192 is one installed textutil adjust surface candidate; generated crate spelling is unverified.
- R264-P193 is one installed textutil umbrella surface candidate; generated crate spelling is unverified.
- R264-P194 has 4 shipped-set textutil package comparisons for catalogue; helper portability remains unverified.
- R264-P195 has 2 no-install deprecation hook unit candidates.
- R264-P196 is one csv package version-range candidate; exported fixture remains unverified.
- R264-P197 has 6 aggregate tcllib table candidates for catalogue; current table rows move to separate packages, and the future aggregate and its install class remain unverified.
- R264-P198 has 3 installed puts source-observer integration candidates; public mutation fixtures and surface closure need verification.
- R264-P199 has 6 installed conditional list-index candidates; preserve Tcl/Jim controls and verify the 117b integration fixture.
- R264-P200 has 4 installed TclOO class candidates; retain profile controls and verify the 117a seam.
- R264-P201 has 3 no-install Tcl namespace public-resolver rewrite candidates; future resolver exports need verification.
- R264-P202 has 3 installed Tcl return descriptor candidates; preserve Tcl/Jim profile controls.
- R264-P203 has 3 installed switch source-layout candidates; native-model boundary and fixture exports need verification.
- R264-P204 has 3 installed iRules when declaration candidates; generic assembly and public fixture need verification.
- R264-P205 has 3 installed iRules source-configuration projection candidates; generic owner and fixture need verification.
- R264-P206 has 3 installed tcllib control descriptor candidates; verify role fixtures.
- R264-P207 has 3 installed variable-output invocation candidates; retain Tcl regexp/scan and Jim controls, and verify fixture exports.
- R264-P208 has 4 Thread candidates: 3 installed integration tests and 1 direct-spec unit candidate; verify exports and constructor helper chain.
- R264-P209 has 4 installed Tcl info descriptor candidates; preserve compiler-source and release controls, verify fixture exports.
- R264-P210 has 4 no-install native vwait protocol candidates; preserve source rows and verify future 117a ownership.
- R264-P211 has 3 installed core profile/event scanner candidates; iRules fixture, public exports and later item 304 boundary remain unverified.
- R264-P212 has 2 installed TclOO native-registration candidates; verify the 117a boundary and public fixture.
- R264-P213 has 3 no-install TclOO callback descriptor rewrite candidates; oo::util package boundary and public fixture need verification.
- R264-P214 has 2 installed mathop registration candidates; retain release and rename controls, verify native-model seam.
- R264-P215 has 3 no-install Tcl source descriptor rewrite candidates; public fixture needs verification.
- R264-P216 has 3 no-install native lowering descriptor candidates; later 117a owner and exports remain unverified.
- R264-P217 has five no-install generated mathfunc cases. Two retain the generator-local absence and pointer-identity assertions.
- R264-P218 is an installed generated math-handler candidate with native-model seam.
- R264-P219 has 2 no-install TclOO helper candidates; oo::util ownership and public fixture remain unverified.
- R264-P220 has 2 no-install core filename-glob contract candidates; verify public exports.
- R264-P221 has 3 installed substitution template candidates; preserve Tcl/Jim profiles and verify native-model seam.
- R264-P222 has 2 lambda selector unit candidates; verify transitive surface reads and owner.
- R264-P223 has 3 installed core object-method candidates; verify native factory boundary and public fixture.
- R264-P224 has 2 shipped catalogue body-role sweep candidates; preserve the full surface universe and iRules layer.
- R264-P225 has 3 installed Tcl descriptor-query candidates; generic resolver ownership and fixture need verification.
- R264-P226 has 2 installed native argument-role hook candidates across Tcl and iRules; verify 117a and fixture exports.
- R264-P227 has 3 installed compiler-descriptor projection candidates; preserve release/refusal controls and verify 117a seam.
- R264-P228 has 3 installed Tcl control-arm descriptor candidates; preserve numeric grammar controls and verify exports.
- R264-P229 has 2 installed source-availability candidates across Tcl, Jim, iRules and overlay; verify the integration fixture.
- R264-P230 has 2 installed Tcl channel protocol candidates; verify invocation-facts fixture and exports.
- R264-P231 has 2 no-install core evaluation-context descriptor candidates.
- R264-P232 has 2 no-install simulator mock-name unit candidates; shared owner needs confirmation.
- R264-P233 has 3 installed dialect-oracle candidates; verify audited command scope and Tcl witness fixture.
- R264-P234 has 4 isolated composite family-surface integration candidates; preserve once-only install and pointer identity.
- R264-P235 has 2 installed authored-source projection candidates; preserve Tcl/TclOO contexts and verify fixture exports.
- R264-P236 has 2 installed trace source-operation candidates; preserve synthetic effect controls and verify public fixture.
- R264-P237 has 2 no-install nested subcommand resolution candidates in core.
- R264-P238 has 2 installed namespace-effect rewrite candidates; verify equivalent public descriptor fixture.
- R264-P239 has 2 no-install core option scanner candidates.
- R264-P240 has 2 installed TclOO copy candidates; verify lifecycle fixture and native-model boundary.
- R264-P241 has 2 no-install core argument-value lifecycle candidates.
- R264-P242 has 2 installed TclOO object lifecycle candidates; verify selected-invocation fixture and exports.
- R264-P243 has 2 registry snapshot identity candidates; current install and proposed synthetic fixture equivalence need review.
- R264-P244 has 2 installed Tcl file descriptor candidates; preserve pinned registration fixtures and verify the 117a seam.
- R264-P245 has 2 no-install Tcl channel black-box oracle candidates; verify witness coverage and test-support ownership.
- R264-P246 has 3 no-install native dictionary recipe candidates; verify item 117a ownership and exports.
- R264-P247 has 8 string-map compiler recipe candidates; public rewrites, full fixture and 117a owner remain unverified.
- R264-P248 has 2 installed Jim info candidates; preserve native inventory fixture and verify 117a seam.
- R264-P249 is an installed Jim namespace descriptor candidate.
- R264-P250 has 2 installed Tcl namespace-delete candidates; verify public fixture.
- R264-P251 has 3 no-install native namespace-binding recipe candidates; preserve native windows and verify 117a ownership.
- R264-P252 has 2 no-install native each/try recipe candidates; preserve original windows and verify 117a ownership.
- R264-P253 has 3 installed native numeric-conversion candidates; retain Tcl/Jim fixtures and verify exports.
- R264-P254 has 2 no-install core world-effect conversion candidates.
- R264-P255 has 3 installed native scalar compiler candidates; preserve pinned TSVs and verify the 117a boundary.
- R264-P256 has 5 no-install intrinsic private invariant candidates; preserve unit coverage and verify 117a owner.
- R264-P257 has 3 installed native-lowering descriptor candidates; verify public fixture and 117a seam.
- R264-P258 has 8 no-install native variable/list grammar candidates; verify later 117a relocation.
- R264-P259 has 5 iRules policy candidates: 3 direct-data and 2 installed; preserve measured byte fixtures and verify owner.
- R264-P260 has 2 no-install core object-system profile candidates.
- R264-P261 has 2 no-install core F5 rule-identity candidates; later item 118 owner needs verification.
- R264-P262 has 4 no-install core pack-hook candidates; private cache equivalence remains unverified.
- R264-P263 has 2 no-install core F5 resolution-evidence candidates; preserve raw transcript fixtures and verify public rewrite.
- R264-P264 has 5 no-install Tcl string fold rewrite candidates; descriptor dependency and public fixture remain unverified.
- R264-P265 has 2 installed core declaration-query candidates; synthetic pack provenance and public fixture remain unverified.
- R264-P266 has 2 no-install native word-splitting candidates; verify later 117a relocation.
- R264-P267 has 2 installed tcllib struct-list role candidates; verify generated package and public fixture.
- R264-P268 has 4 Tcl regsub candidates: 2 installed and 2 direct descriptor/resolver cases; public fixture equivalence needs verification.
- R264-P269 has 3 installed Tk/ttk object metadata candidates; verify profile fixtures.
- R264-P270 has 3 no-install native compiler release candidates; verify later 117a relocation.
- R264-P271 has 2 installed native introspection compilation candidates; preserve implementation identity and verify fixture.
- R264-P272 has 5 no-install core repeated-argument layout unit tests using public index calculations.
- R264-P273 has 4 no-install core generic relation unit tests with local synthetic facts.
- R264-P274 has 11 no-command-install native expression unit candidates; item 117a owner and exports remain unverified.
- R264-P275 has 5 no-command-install source-file protocol unit candidates; item 117a owner and exports remain unverified.
- R264-P276 has 2 no-command-install core state-transition descriptor unit tests.
- R264-P277 has 4 no-install native catch protocol unit candidates; corpus fixture and item 117a owner remain unverified.
- R264-P278 has 4 no-install substitution-kind unit candidates; option-table ownership remains unverified.
- R264-P279 has 3 no-command-install native dictionary unit candidates; item 117a owner and corpus path remain unverified.
- R264-P280 has 6 no-install core world-effect algebra units.
- R264-P281 has 2 no-command-install native array units; item 117a owner and environment fixtures remain unverified.
- R264-P282 has 6 no-install core security-floor unit candidates, including one public rewrite; source-declaration gate remains outside.
- R264-P283 has 2 no-command-install native stock-list unit candidates; item 117a owner remains unverified.
- R264-P284 has 6 no-install core invocation-word unit candidates.
- R264-P285 has 2 no-install core public return-effect integration candidates; item 117a vocabulary overlap remains.
- R264-P286 has 4 no-install core stamp-window unit candidates.
- R264-P287 has 2 no-install Tcl channel validation candidates; production grammar dependency and fixtures remain unverified.
- R264-P288 has 7 no-install native compiler-word unit candidates; item 117a owner and corpus fixture paths remain unverified.
- R264-P289 has 2 no-install Tcl namespace spec candidates; 117a vocabulary overlap remains.
- R264-P290 has 4 no-command-install declared-transfer candidates; synthetic host and 117b boundaries remain unverified.
- R264-P291 has 2 no-install native switch candidates; item 117a overlap remains.
- R264-P292 has 5 no-command-install native regexp candidates; four public rewrites and item 117a ownership remain unverified.
- R264-P293 has 2 no-install native error unit candidates; item 117a owner remains unverified.
- R264-P294 has 5 no-install native list-operation unit candidates; item 117a owner and corpus paths remain unverified.
- R264-P295 has 2 no-install native introspection unit candidates; item 117a owner and corpus paths remain unverified.
- R264-P296 has 4 no-command-install native namespace-upvar candidates; item 117a owner, helper chain and corpus paths remain unverified.
- R264-P297 has 3 no-install native word projection candidates; item 117a owner and corpus path remain unverified.
- R264-P298 has 4 no-command-install native string-range candidates; item 117a owner and helper chain remain unverified.
- R264-P299 has 3 no-command-install native string-replace candidates; item 117a owner and helper chain remain unverified. A private expected-value case stays outside.
- R264-P300 has 3 no-command-install native string-operand candidates; item 117a owner and helper chain remain unverified.
- R264-P301 has 2 no-command-install native procedure candidates; item 117a owner remains unverified.
- R264-P302 has 4 no-install core command-table selector candidates; resolver exports remain unverified.
- R264-P303 has 3 no-install snit handle descriptor candidates; surface ownership and exports remain unverified.
- R264-P304 has 4 no-install native StringIs unit candidates; item 117a owner remains unverified.
- R264-P305 has 3 no-install core pattern vocabulary candidates; test helper portability remains unverified.
- R264-P306/G39 groups two no-install unit candidates in `rust/tcl-lib-spectcl/src/grammar.rs`. Keep the public grammar and canonical-spelling assertions and drop the disconnected it_4 installer when moving them. Both historical fallback modes passed.
- R264-P307 has 4 no-install Tcl trace descriptor candidates; public fixture remains unverified.
- R264-P308 has 2 no-install Tcl array descriptor candidates; public fixture remains unverified.
- R264-P309 has 2 no-install Tcl prefix descriptor candidates; public fixture remains unverified.
- R264-P310 has 2 no-install Tcl rename descriptor candidates; public fixture remains unverified.
- R264-P311 has 2 no-install Tcl scan descriptor candidates; public fixture remains unverified.
- R264-P312 has 2 no-command-install native list-replace candidates; item 117a owner and helper chain remain unverified. A private expected-value case stays outside.
- R264-P313 has 2 no-command-install native info-exists unit candidates; item 117a owner and fixture paths remain unverified.
- R264-P314 has 1 Tcl info-installed native info-exists integration candidate; surface roster and 117a owner remain unverified.
- R264-P315 has 3 no-command-install BPF spec candidates; aggregate exports and constructor chain remain unverified.
- R264-P316 has 3 no-install native command-literal candidates; item 117a owner remains unverified.
- R264-P317 has 4 no-install Tk treeview descriptor rewrites; aggregate fixture remains unverified.
- R264-P318 has 2 no-command-install native bootstrap candidates; owner remains unverified.
- R264-P319 has 3 no-install struct-tree descriptor rewrites; aggregate fixture remains unverified.
- R264-P320 has 1 no-install struct-graph descriptor rewrite; aggregate fixture remains unverified.
- R264-P321 has 8 no-command-install release compilation candidates; 117a/117b ownership remains unverified.
- R264-P322 has 3 no-install iRules event-fact candidates; generated table ownership remains unverified.
- R264-P323 has 4 no-command-install tmsh syntax candidates; named surface ownership and exports remain unverified.
- R264-P324 has 3 no-install native format owner-unit candidates; private selector public equivalence and item 117a owner remain unverified.
- R264-P325 has 4 no-command-install iApp metadata candidates; surface export remains unverified.
- R264-P326 has 2 shipped-install tcltest C-harness candidates; minimum closure remains unverified.
- R264-P327 has 2 shipped-install base32 differential candidates; oracle fixture, minimum closure and 117b overlap remain unverified.
- R264-P328 has 1 no-command-install native namespace-string unit candidate; item 117a owner remains unverified.
- R264-P329 has 2 Tcl namespace-installed native string integration candidates; item 117a owner remains unverified.
- R264-P330 has 3 all-resolver-surface registry integration candidates; public enumeration and minimal closure remain unverified.
- R264-P331 has 2 Tcl-installed reference-body rewrites; caller lookup and 117b boundary remain unverified.
- R264-P332 has 2 no-command-install native RMW candidates; 117a owner and Jim environment seed remain unverified.
- R264-P333 has 1 Tcl/Jim-installed native RMW integration candidate; minimum closure remains unverified.
- R264-P334 has 2 no-command-install native upvar units; item 117a owner and fixture paths remain unverified.
- R264-P335 has 1 Tcl-installed native upvar integration candidate; item 117a owner and minimum closure remain unverified.
- R264-P336 has 2 shipped-install source-presentation candidates; fixture exports and minimum closure remain unverified.
- R264-P337 has 3 no-command-install native TclOO compilation candidates; item 117a owner and helper chain remain unverified.
- R264-P338 has 3 no-command-install scripted-distribution candidates; item 117a owner and capture fixture paths remain unverified.
- R264-P339 has 16 shipped-install registry metadata candidates; helper wiring and minimum closure remain unverified.
- R264-P340 has 3 no-install ILX descriptor candidates; core/surface ownership remains unverified.
- R264-P341 has 2 Tcl-installed ordered-evaluation oracle candidates; 117b boundary and minimum closure remain unverified.
- R264-P342 has 2 no-install core snapshot JSON candidates; exports remain unverified.
- R264-P343 has 1 no-command-install F5 profile snapshot candidate; surface owner remains unverified.
- R264-P344 has 2 no-install core descriptor-key rewrites; public fixture remains unverified.
- R264-P345 has 2 no-command-install native publication candidates; 117a owner and environment fixture remain unverified.
- R264-P346 has 1 no-install core deferred-body candidate; dialect owner remains unverified.
- R264-P347 has 1 installed Tcl after candidate; minimum closure remains unverified.
- R264-P348 has 1 no-install core array-iteration candidate.
- R264-P349 has 1 no-install Tcl channel catalogue candidate; future lookup remains unverified.
- R264-P350 has 1 installed channel projection candidate; pointer-identity rewrite remains unverified.
- R264-P351 has 10 shipped-install conditional lappend candidates; owner and private-view equivalence remain unverified.
- R264-P352 has 1 no-install core completion-boundary unit candidate; dialect owner remains unverified.
- R264-P353 has 2 no-install snapshot unit candidates; JSON public-equivalence remains unverified.
- R264-P354 has 2 no-install core CommandSpec candidates.
- R264-P355 has 1 no-install core synopsis rewrite candidate; public parity remains unverified.
- R264-P356 has 1 no-command-install dictionary completion candidate; helper chain remains unverified.
- R264-P357 has 1 no-command-install native procedure candidate; item 117a owner remains unverified.
- R264-P358 has 2 no-command-install core iteration-transfer candidates; helper chain remains unverified.
- R264-P359 has 1 no-install namespace ownership unit candidate; private map parity remains unverified.
- R264-P360 has 1 shipped-install namespace ownership integration candidate; live seed and minimum closure remain unverified.
- R264-P361 has 1 no-command-install package-train candidate; fixture chain remains unverified.
- R264-P362 has 1 shipped-install catalogue lifecycle sweep; public parity and roster remain unverified.
- R264-P363 has 1 no-install Tcl completion oracle candidate; test-support owner remains unverified.
- R264-P364 has 2 no-command-install extension-host candidates; thread-local fixture parity remains unverified.
- R264-P365 has 2 no-install fileutil traverse descriptor rewrites; package-local export remains unverified.
- R264-P366 has 2 no-install argparse descriptor rewrites; aggregate export remains unverified.
- R264-P367 has 2 no-install Tk text descriptor rewrites; aggregate fixture remains unverified.
- R264-P368 has 2 no-command-install Tk command descriptor rewrites; aggregate export remains unverified.
- R264-P369 has 2 no-install Tk notebook descriptor rewrites; exact public fixture remains unverified.
- R264-P370 has 2 no-command-install Tk descriptor candidates; alias fixture remains unverified.
- R264-P371 has 2 installed Tcl try integration candidates; minimum closure remains unverified.
- R264-P372 has 6 installed Tk instance candidates; live seed and minimum closure remain unverified.
- R264-P373 has 1 Tcl set-installed source-write candidate; minimum closure remains unverified.
- R264-P374 has 1 Tcl/Jim set-installed source-write candidate; minimum closure remains unverified.
- R264-P375 has 2 no-command-install native coroutine candidates; live environment seed and item 117a owner remain unverified.
- R264-P376 has 2 no-command-install native package protocol candidates; item 117a owner and helper chain remain unverified.
- R264-P377 has 2 no-install Tcl channel protocol units; post-split lookup remains unverified.
- R264-P378 has 1 no-command-install channel oracle candidate; witness fixtures and 117a overlap remain unverified.
- R264-P379 has 1 shipped-install channel configuration candidate; live seed and closure remain unverified.
- R264-P380 has four no-install Tcl mathop cases. Three retain the generator-local scope, including the bare-name absence controls and name-pointer identity.
- R264-P381 has 4 no-command-install native procedure candidates; item 117a owner and fixture paths remain unverified.
- R264-P382 has 5 no-install cross-provider special-variable candidates; raw-row catalogue parity remains unverified.
- R264-P383 has 2 shipped-install startup candidates; live seed and optional witnesses remain unverified.
- R264-P384 has 1 no-install iRules variable iteration candidate; owner remains unverified.
- R264-P385 has 1 no-command-install precision candidate; live Jim seed remains unverified.
- R264-P386 has 1 no-command-install native error-variable oracle candidate; live seeds remain unverified.
- R264-P387 has 7 no-install F5 evidence candidates; item 301 owner remains unverified.
- R264-P388 has 1 no-install iRules command-presence candidate; cross-context owner remains unverified.
- R264-P389 has 1 no-install evidence/event-policy candidate; cross-owner boundary remains unverified.
- R264-P390 has 3 no-install package protocol oracle candidates; test-support and witness availability remain unverified.
- R264-P391 has 1 Tcl/Jim-installed range-fold rewrite candidate; live seeds and minimum closure remain unverified.
- R264-P392 has 4 no-command-install Tcl literal-fold adapter rewrites; callback parity remains unverified.
- R264-P393 has 2 no-install Tcl list descriptor rewrites; aggregate export remains unverified.
- R264-P394 has 1 no-install Tcl dict descriptor candidate; orphan enumeration parity remains unverified.
- R264-P395 has 1 Tcl dict-installed integration candidate; minimum closure remains unverified.
- R264-P396 has 6 no-install iRules corpus candidates; evidence dependencies remain unverified.
- R264-P397 has 2 shipped-install F5 corpus integration candidates; live seed and minimum closure remain unverified.
- R264-P398 has 1 no-command-install tcl-dialect profile candidate.
- R264-P399 has 1 no-install Tcl surface release-window candidate.
- R264-P400 has 2 no-command-install Tcl string-is fold rewrites; callback parity remains unverified.
- R264-P401 has 1 no-install string-is grammar isolation rewrite; thread-local restoration remains unverified.
- R264-P402 has 2 shipped-install string descriptor candidates; live seed and minimum closure remain unverified.
- R264-P403 has 1 no-install Tcl namespace role rewrite; public fixture remains unverified.
- R264-P404–P407 each contain 1 installed DES, csv, lambda or unicode descriptor candidate; minimal closures remain unverified.
- R264-P408–P409 each contain 1 no-install control or generator descriptor candidate; package-local exports remain unverified.
- R264-P410 has 14 public registry-core descriptor and value candidates without command installation; catch and case-body tests read compiled environment data. Preserve fixtures and verify exports.
- R264-P411–P416 contain 13 installed construction, declaration, regex, snapshot, source-layout and pattern candidates; preserve live versus compiled environment inputs and verify minimal surface closures. P417 is one no-install FormKind integration assertion. Exact target and harness parity remain open.
- R264-P418–P424 contain 13 installed inheritance, role, effect, alias, option and source-definition candidates. P425 has 2 no-install core descriptor candidates. Verify fixtures, installation closure and public exports.
- R264-P426–P430 each contain 1 installed Jim package, Tcl package, cross-surface package transition, clay or Tk provider candidate. Verify named owner, fixture, exports and minimum installation closure.
- R264-P431 has 6 no-install Tcl descriptor rewrite candidates; public aggregate exports and one classvariable rewrite need verification. P432 has 1 no-install Jim inventory candidate; move its native fixtures and verify exports.
- R264-P433–P439 contain 15 dialect-profile, iRules, Tcl object, Snit, registry-context and tmsh integration candidates. Preserve selected contexts and exact iApps tmsh subset; confirm owner, fixtures and installation closure.
- R264-P440–P453 contain 20 context, source registration, body-role, control-arm, index, display, source-path and transition candidates. Preserve live or compiled environment distinctions, selected surface rosters and registration synchronisation. Exact targets and fixture exports remain unverified.
- R264-P454–P467 contain 20 Tcl/Jim, BPF, ticklecharts, catalogue evidence, selector, registry isolation and SslicTcl candidates. Preserve original surface rosters, test-local fixtures, oracle data and process isolation; owner and exact target remain provisional.
- R264-P468 has 2 no-install Tcl descriptor rewrites; P469–P471 each contain an installed lset, unknown, or differential-template candidate. Preserve cross-dialect and oracle fixtures, and verify exports and closures.
- R264-P472–P480 contain 15 grammar, value-transfer and whitelist candidates. Preserve exact grammar vocabularies, live profile inputs and full registry sweeps; fixture and target exports remain unverified.
- R264-P481–P483 are individual SpecTcl, Thread and Tk no-install descriptor rewrites; P484 holds 6 Tcl fold candidates with optional oracle/test-support needs; P485 is the fresh-process catalogue installation contract. Verify public exports and fixture parity.
- R264-P486 has 5 no-install native-format public candidates and P487 has 1 installed registration candidate. Item 117a owner alternatives remain open; private format predicates without proven public equivalents remain outside.
- R264-P488 keeps 4 no-install doctests with their owning public APIs; the other 2 doctests remain outside pending dependency-legal setup. P489–P492 contain 4 descriptor, display, intrinsic and release-range candidates with distinct fixture requirements.
- R264-P493 contains 10 no-install native compiler and selector candidates; keep existing registry and item-117a ownership alternatives, original profile fixtures and public exports under review. The installed compiled-bodies case remains outside pending public setup equivalence.
- R264-P494–P495 contain 15 no-install native procedure and protocol candidates. Preserve live versus compiled profiles, captured fixtures and the registry/item-117a ownership alternatives.
- R264-P496–P501 contain 8 installed native worker, list-index, vwait and result-contract candidates. Preserve all profile inputs, captured windows and existing registry/item-117a owner alternatives.
- R264-P502 is one full-catalogue plus iRules body-role sweep; P503 is one no-install public stamp-window candidate retaining item-117a alternatives.
- R264-P504 contains 8 no-install native selector, scalar, integer and try candidates. Preserve public observations, compiled profile inputs, test-support fixtures and item-117a owner alternatives.
- R264-P505–P508 contain 11 native compiler candidates with existing item-117a alternatives and source-specific profiles; P509 retains 3 no-install extension detector cases in their existing registry harness. Preserve captured fixtures and unresolved exports.
- R264-P510 has 4 no-command-install detector and profile metadata integration candidates; preserve live environment definitions, content-signature controls and current harness.

Independent review withdrew five original G3 tests pending cross-surface ownership: the Tk loader also checks shipped composition; Tcl 9 visibility includes F5; leading-zero selection includes Tcl and F5/iApps; descriptor selection compares BPF, TclOO and Tcl; taint lookup compares base and iRules. Three iRules invocation tests now join G7 and the Tcl regexp descriptor joins G4. Generic ingress/profile tests remain core candidates when their subject is the core selection invariant. All existing install and fixture caveats still apply.

Independent G1 review retained the public SecurityFloor rewrite and compiled-environment context tests. It removed the provider-wide special-variable negative until the post-split fixture is known, and retained a private logical-append invariant locally pending a public equivalent. A list representation assertion has an exact public ConstValue equality rewrite.

G4 includes 15 Tcl return-type tests and two Tcl regexp/regsub role or fold tests. Independent source review found only Tcl command assertions; preserve the shipped fixture and compiled environment until a narrower install and extracted exports are verified.

A further independent source audit placed 12 invocation-fact and four completion-route tests with their Tcl command surface (G4); one Tcl/Jim list-length completion comparison remains held across surfaces. Four synthetic-descriptor invocation cases remain core integration candidates pending an executed no-install fixture rewrite.

Fifteen argument-role and presentation tests assert Tcl-authored descriptor facts and join G4. Five adjacent tests remain core registry integration candidates for the generic query algorithm; shipped fixtures and extracted exports remain unverified.

Six additional trace and dict role cases assert Tcl-authored descriptor facts and join G4. Generic role-query cases remain registry integration candidates; shipped fixtures and extracted exports remain unverified.

A 61-row invocation/role audit moved 50 named Tcl descriptor cases to G4 and two tcltest option cases to G6; seven generic synthetic-fixture cases remain registry integration candidates. A Tcl/Jim role comparison and a Tcl/native-model comparison remain ungrouped cross-owner holds. Retain current installed and environment fixtures until narrower closures are verified.

A subsequent surface audit moved 29 named Tcl descriptor/trait cases from G3 to G4 and held three Tcl/Jim comparisons. G2 removed six cross-owner assertions, five cases needing surface-local public fixtures, one oo::util-only case and one tcl-value-syntax case. Its BPF public rewrite must call the Tcl surface hook directly: the generic registry query reads installed hooks. All post-split fixtures remain unverified.

Additional source review places four literal-kernel cases with existing tcl-cmd-core, holds four cross-owner fold comparisons and three future special-variable fixtures, and holds one core/Tcl recipe boundary. Two Tcl/Jim callback comparisons remain ungrouped. Thirteen Tcl completion/timing assertions join G4; their current full install and oracle fixtures are retained.

Nine additional installed invocation tests assert Tcl-specific form, option, availability or subcommand facts and join G4. Generic resolver and adapter tests remain in G3 pending further owner review.

An independent source audit added 27 Tcl-only command registration and descriptor integration candidates to G4. Two info tests comparing Tcl source witnesses and native compiler metadata remain held across owners; private-module helper tests remain outside the group. Preserve SHIPPED and per-test release fixtures.

Follow-up source review held the zipfs lookup test because it independently asserts the tcl-dialect Tcl 9 release roster; preserve both subjects.

G4 also includes 12 integration trait-membership tests over named Tcl commands; keep their current shipped and static-context fixtures until the narrower surface closure is verified.

A source audit placed the ungrouped Tk destroy teardown test in G5; its RuleLoader context and SHIPPED installation remain required pending narrower-fixture verification.

Owner decision 3 recheck places 54 it_4 cases in R264-G11: their asserted transfer results are registry-core contracts and Tcl descriptors are inputs. Three cases also independently assert Tcl declaration or alias facts and remain held. Retain SHIPPED and distinguish the 16 core-only P75 cases.

Fifteen additional integration cases assert Tcl-authored registry metadata and join G4; generic lookup/body algorithms, Tcl/Jim comparisons and whole-roster sweeps remain outside this cohort.

G4 adds six named Tcl descriptor cases and three curated Tcl 8.6/9.0 oracle comparisons. Preserve their original witness discovery/skip behaviour and SHIPPED fixture; TclOO private/future export and native-compiler comparisons remain outside.

Provisional work package **R264-TCL1** is exactly the union of G2 and G4: 375 tests (268 a, 101 b, 6 b?). It pairs Tcl surface unit tests with the separate `rust/tcl-dialect-tcl-it` installed harness. The G2 unit cases must not acquire a catalogue dev-edge; G4 retains the surveyed SHIPPED installation as one class; named-only installs remain unverified narrowing follow-ups. Preserve each documented release/oracle fixture. The six b? rows, public rewrites, exports and fixture parity remain open, so this is a planning bundle rather than an approved mechanical move. The per-test `execution_group` column records membership; the union does not add tests.

Correction after direct-body recheck: `descriptor_coordinate_cache_preserves_bytes_collisions_and_old_generations` uses public snapshot APIs; the private-field attribution applied to adjacent tests, not this body. It is an installed G3 candidate. A separate native-procedure attachment test has a proposed no-install public Surface::specs rewrite; compile and parity remain unverified.

Owner decision 3 recheck withdrew 18 generic registry-query tests from the Tcl surface cohort: Tcl descriptors are fixtures, while the asserted contract is core selection/resolution. They remain ungrouped registry-it candidates pending their per-test install class. One exact shipped reverse-index assertion is a catalogue own-tests candidate. Preserve all controls and existing installs.

R264-G11 is a 57-test registry-it candidate package (57 a), retaining SHIPPED and original parent/leaf fixtures; exports, split build and any narrower named-surface install remain unverified. It has no identified P04–P12 overlap.

Provisional work package **R264-CORE1** is exactly G1, G11, G12 and G13: 458 tests (446 a, 9 b, 3 b?). Its registry-core own tests use no surface installation; its separate `rust/tcl-registry-it` harness retains SHIPPED for 57 value-transfer, 15 invocation and 36 core-query cases. No P04–P12 overlap is identified in these rows. Public rewrites, helper parity and split-build dependencies are unverified; the group is not a mechanical move instruction. Per-test `execution_group` membership defines the union without adding tests.

R264-G12 contributes 15 core invocation-resolution tests to REG1. Preserve SHIPPED in the integration harness; a named Tcl core install is a narrower unverified follow-up.

R264-G13 contributes 36 generic core-query tests to REG1. They retain the current SHIPPED fixture; a named Tcl surface is a recorded, unverified narrowing follow-up.

Decision 3 recheck moves three registry API contract cases into G13. Two tests independently assert Tcl descriptor data and generic registry behavior, so their future split is held pending equivalent coverage.

An additional 15 option, argument-role and trait-query cases assert generic core selection/projection using Tcl descriptors as fixtures; they join G13. Their command-specific expected results and current SHIPPED setup must be preserved.

The G4 install audit found no current named-install macro calls: SHIPPED is the surveyed class, while earlier named-only notes are proposals. The exact projected branch-selected trait-carrier roster is a catalogue own-tests candidate, not a single-surface test.

Two package-require layout tests join G2: public descriptor callbacks preserve their fixed-input role, byte and refusal assertions, without installing a command store. The relocated fixture still needs compilation.

R264-G14–G19 group nine installed surface tests: DES 1, lambda 1, unicode 1, control 3, struct-list 2 and clay 1. They retain SHIPPED and their explicit fixtures in the proposed library integration harnesses. See the P3 notes below for G20 (Ticklecharts) and G21 (Thread). G5 adds four named Tk descriptor cases, retaining Tcl/Tk 9.1 context.

R264-G22–G25 are separate installed surface packages: report 3, textutil-adjust 1, textutil 1 and csv 1, each targeting its matching `tcl-lib-…-it` harness. G5 adds three Tk callback-role cases and G7 adds five iRules HTTP descriptor cases. Preserve SHIPPED and original profile or descriptor-insertion fixtures; narrower closure and harness exports remain unverified.

R264-G7 includes five iRules taint descriptor cases; retain the SHIPPED fixture and explicit `load_irules()` with the existing query contexts. Generic prefix, surface-admission and colour-implication subjects remain separate.

R264-G3 includes fourteen clause-resolver rewrite candidates with Tcl grammar inputs. Keep the SHIPPED fixture and each role, timing and defect assertion; the public lookup rewrite and narrower closure remain unverified. The all-shipped keyword sweep and the array-for release-availability comparison remain separate pending their respective ownership/fixture review.

R264-G3 includes two Tk instance callback-role resolver cases. Keep the callback metadata fixture, including ambient package rows, and the Tk environment/Tcl 8.6 no-Tk negative control; smaller closure and integration exports remain unverified. Their fallback-off results are NOT_INSTALLED fixture failures.

R264-G4 includes nine Tcl taint-source, sanitiser and sink descriptor cases. Preserve SHIPPED and their exact command/form controls; a narrower surface closure is unverified. The mixed Tcl/HTTP sink and generic coercion cases stay separate.

R264-G26 contains four no-install literal-value unit rewrite candidates in existing `tcl-cmd-core`: dictionary folds and parsing, release-neutral index parsing, and list splitting. The optional Tcl witness uses its existing `tcl-test-support` dev-dependency; preserve missing-oracle behaviour and verify imports and fixture parity after the split. The private registry adapter and cross-provider comparisons remain outside.

R264-G6 includes four public tcltest lifecycle contract cases and one symbol-kind case. Retain SHIPPED, captured lifecycle and named package-release fixtures; the separate tcltest-executable surface and mixed-provider symbol checks remain outside.

R264-G2 adds four Tcl special-variable data candidates with no current install. Public special-variable observations cover the private helper assertions, but a surface-local row fixture/export after the split remains unproved; retain b? and verify no dev-edge. The version-bit case also asserts generic SurfaceQuery identity and remains held for its two-owner boundary.

R264-G7 includes five further iRules descriptor cases: structural sink options, CloudDocs source, `when` symbol/body metadata and BIG-IP 21.1 version gates. Preserve SHIPPED, explicit F5 contexts and load helpers; other-provider controls and whole-set sweeps remain separate.

R264-G27 groups twelve no-install iRules event-table unit candidates. Provisional **R264-IRULES1** combines G27 with the 33 installed G7 candidates: 45 a tests in the iRules owner unit and separate `tcl-lib-irules-it` harness. Event mechanisms remain core until item 304; preserve the named event-table assertions and verify the future surface layout, SHIPPED fixture and exports. No independent scanner or mixed-provider cases join this bundle.

R264-G28 groups twelve no-install Tk descriptor unit candidates. Provisional **R264-TK1** combines G28 with 20 installed G5 candidates: 32 a tests in the Tk owner unit and separate `tcl-lib-tk-it` harness. Preserve the Tk release, callback, lifecycle and documentation assertions; future surface layout, public exports and SHIPPED fixture parity remain unverified.

R264-G3 includes three public same-frame body-role query cases. Retain SHIPPED and the exact Tcl structural, same-frame and unknown-command controls; the narrower install and extracted integration fixture remain unverified.

R264-G4 adds three installed Tcl body-kind, for-loop and set arity descriptor cases. Preserve SHIPPED and the exact public metadata checks; the body-kind case does not itself select Tcl 8.6.

R264-G11 adds three selected lindex value-transfer cases using Tcl release profiles as inputs to the registry-core relation. Preserve operand IDs and exact byte, malformed, unavailable and dynamic-input controls. Retain SHIPPED until the narrower closure and extracted helper/exports are verified.

R264-G1 adds seven no-install registry package-version API cases using literal inputs. Their public wrapper checks do not assign the delegated comparison or grammar implementation away from tcl-dialect; preserve the exact bounds and comparison assertions.

R264-G3 includes three generic lookup cases for specificity, last-registration tie breaking and rooted builtin names. Preserve SHIPPED, synthetic insertion order and Tcl profile/unknown-name controls; a narrower fixture and extracted integration harness remain unverified.

R264-G1 includes seventeen no-install native-result contract units for item 264. Compiled `InvocationDialect` environment data is not an installed registry read. Item 117a separately records the later native-model candidate and selector-ownership review; it does not add tests to this package.

R264-G29 holds four no-install HTTP descriptor unit candidates (b?). Their current local `spec()` fixture checks callback timing/arity, options, release gates and security fields; the `tcl-lib-http` path and owner-local fixture portability remain unverified. A future `tcl-lib-http-it` companion may host registry-reading cases; no new public aggregate export or dev-edge is implied.

R264-G30 groups six `tcl-catalogue/tests/` candidates whose assertions sweep the assembled base or the explicitly loaded iRules view. Retain SHIPPED, the existing explicit layer loads, exact materialized-view checks and nonvacuous controls; do not infer that these fixtures cover every possible overlay. Extracted catalogue fixture parity remains unverified.

R264-G1 adds thirteen no-install intrinsic-catalogue candidates (12 a, 1 b). Preserve public ID, family, guard and version-axis checks; the hash case needs the named public digest rewrite and existing sha2 dependency verified. Later intrinsic/native-model ownership remains cross-inventory and does not add tests.

R264-G1 includes three no-install doctests attached to the public completion selector, procedure-boundary route and VERSION APIs. Keep each example on its own API; the separate native-compilation topology doctest stays attached pending item-117a ownership.

R264-G3 includes three public stamp-window selection cases with synthetic descriptors. Preserve SHIPPED, the explicit release queries and hook-ID assertions; these tests do not execute compiler hooks. A narrower no-install fixture and extracted harness remain unverified.

R264-G3 includes three public registry snapshot schema, repeat-determinism and entry-lookup cases with finite Tcl/F5 profile inputs. Preserve SHIPPED and `static_context_for` contexts; full catalogue-roster and separate graph API assertions remain outside.

R264-G3 includes four public semantic-operation stamp-window selection cases with synthetic descriptors. Preserve SHIPPED, the explicit release queries and hook-ID assertions; these tests do not execute compiler hooks. A narrower no-install fixture and extracted harness remain unverified.

R264-G2 includes fifteen Tcl format callback rewrites. In the current source, public `CommandSpec::run_const_fold` calls the exact `fold_format` function registered by the format spec with unchanged arguments/version; the future Tcl-surface export and extracted fixture are unverified. No installed registry is required for direct descriptor construction.

R264-G3 includes two generic instance-method lookup cases using synthetic object descriptors. Preserve SHIPPED, breadth-first diamond ordering and explicit package/release controls; a narrower fixture and extracted harness remain unverified.

R264-G1 adds fourteen no-install declaration-model candidates (13 a, 1 b) using synthetic declarations. The replacement test needs its documented public iteration rewrite; the separate catalogue/document comparison remains outside.

R264-G3 includes two generic argument-query cases. Preserve SHIPPED, the synthetic resolver mutation and the Tk entry descriptor input; the latter does not select Tcl 8.6. Narrower closure and extracted fixture remain unverified.

R264-G31 groups three public family-placement integration candidates in a separate `tcl-registry-it/tests/family_surface.rs` binary. Their one process-global installation combines SHIPPED and the synthetic Jim probe; it must not follow a separate SHIPPED install. Preserve the family, universe and base-extension controls. The fourth pointer-identity case remains separate pending its item-499 public-contract review; future fixture parity remains unverified.

R264-G1 includes ten no-install reference-body scan/declaration candidates (7 a, 3 b?) that stay in core under owner decision 2. Compiled lexer environment data is not an installed registry read. The caller-supplied lookup change and three private/equivalence caveats remain unverified; the installed whitelist and callback-table cases stay separate.

R264-G3 includes three public layer-loading cases. Preserve SHIPPED and explicit iRules loads, the lookup/enumeration visibility controls, and both distinct idempotence entry points; extracted fixture parity remains unverified.

R264-G1 adds two no-install public native lookup-policy cases. Preserve exact Tcl/Jim/F5 protocol controls; InvocationDialect reads compiled environment metadata and does not require a command-surface install.

R264-G3 includes two core package-floor projection cases using synthetic Tk rows. Preserve SHIPPED, both insertion orders, built-in/ambient profiles and exact admitted/absent controls; extracted fixture and narrower closure remain unverified.

R264-G3 includes four registry codegen-stamp identity/site cases. Preserve SHIPPED, selected Tcl descriptors, alias/window and subcommand controls; these assert registry stamp results, not the excluded codegen crate tests. The narrower closure and extracted harness remain unverified.

R264-G1 includes three no-install value-transfer integration cases with detached inputs and state. Preserve exact finite-dictionary, store-validation and ordered-write assertions. Their item-117b ownership caveat remains recorded; no installed command surface is read on these fixture paths.

R264-G1 adds four detached no-install value-transfer cases for cell writes, synthetic abstention precedence, unavailable facts and proved defaults. Preserve exact input/result controls; item-117b ownership remains separately recorded.

P3 landed G32 as two no-install argparse descriptor rewrites in registry-it. The installed caller-frame case is recorded separately.

R264-G1 adds two no-install format-transfer cases with detached literal inputs and compiled release profiles. Preserve exact output, decline and release-ambiguity controls; no interpreter witness is executed by these bodies. Item-117b ownership remains separately recorded.

P2 superseded G33. Six BPF cases landed in registry-it, including three direct descriptor tests and three tests with shipped lookup or selection fixtures. The per-test ledger records their landed locations and historical evidence.

R264-G1 adds two no-install handler-chain cases with public detached links and compiled numeral grammar. Preserve first-match, fallthrough, completion-code and release controls; no interpreter is launched. Item-117b ownership remains separately recorded.

R264-G6 adds three tcltest lifecycle selection cases. Preserve SHIPPED, exact option-value/invalid/dynamic controls and selected operand positions; narrower installation and the extracted helper remain unverified.

R264-G3 includes four generic provider-relation cases. Preserve SHIPPED, the installed provider universe and exact Tcl/Jim/Tk/Expect/F5 context controls; package metadata is input to the relationship query. The no-install package-hosting sibling remains separate.

R264-G34 groups two installed Jim descriptor candidates in a proposed `tcl-dialect-jim-it` harness. Preserve SHIPPED, Jim arithmetic arities, package inventory and list/names controls. The narrower closure and extracted public fixture remain unverified; compiled InvocationDialect metadata does not itself require installation.

Two G4 TclOO info tests preserve release-filtered object/class subcommand names and resolver choices in `tcl-dialect-tcl-it`. Both pass in the historical fallback-on run and directly report NOT_INSTALLED on isolated fallback-off reruns. Retain SHIPPED and release-specific context; a narrower installation and extracted public exports remain unverified. Pinned expected answers are not a live Tcl oracle.

P3 landed the five Thread cases in registry-it. Four use SHIPPED and insertion of Thread descriptors, including the public send-layout rewrite. The shared-store test uses the public descriptor export without install.

P3 landed G20 as a public Ticklecharts lookup test with SHIPPED. A registry constructed from only the exported Ticklecharts surface remains an unverified alternative.

Five definer library tests use selected TclOO, Snit or Itcl grammar constants to observe public registry grammar behaviour. Plan no-install registry-it placement when the referenced surface grammar exports are available. Keep the current tests until then.

The two it_3 direct cross-family grammar cases join the same proposed registry-it destination (two b). Their current integration installer is disconnected from the constant-only assertions. Retain built-in method reach, bare-word construction and member-body command controls. Public imports and the no-install harness remain to be verified.

G8 retains its four installed SpecTcl grammar and role tests together. They use SHIPPED today. A named SpecTcl/Tcl/Tk install is a candidate for a separate test process after the extraction can reproduce the original profile and package controls. Avoid mixing that install with SHIPPED in the same process.

G37 assigns one P7 evidence test to TMSH integration (b). Its current installed iApps list is filtered to the tmsh:: view. Read the dedicated TMSH roster after extraction and preserve the minimum count, unknown effects and absence of pure Tcl releases. The exact exported ID, roster parity and named-only process install remain to be verified.

Decision 4 review assigns six private tests to their existing no-install registry unit homes (four pack-hook and two state-transition tests). Their private premises have no exact public substitute in the current API, so retain them without new visibility and record each rationale under item 499. They remain marked ? in the public move taxonomy. Four snapshot tests still use the historical installed fixture. The forced fingerprint collision is a correctness invariant with a proposed detached fixture. For the cache identity assertions, preserve public snapshot answers and evaluate the private interning checks under item 499 before changing coverage.

Ten more private tests have owner-local dispositions under decision 4. The core keeps the security floor, native registration cache, prerequisite index, two package-floor cases, Tcllib descriptor constructor, option-value walker and ConstOps append invariant. The iRules constructor and Tcl dict table checks stay with their respective extracted surface modules. These ten retain the `?` marker in the public move taxonomy. The native registration and prerequisite tests need a verified core-owned fixture before their current install path shrinks. Four legacy parity tests and the legacy cache-sharing check stay in the current core unit harness pending individual item 499 evidence.

Two Tcl fixture reductions remain conditional. The 16 clause resolver tests can use a Tcl-only install in their own registry-it process, since the keyword-owner query still needs an installed base. Preserve Tcl release projection and the 9.0 array-for boundary. Ten direct option-effect cases can use a detached registry built from Tcl SURFACE and keep their selected descriptor and exact options assertions. The regexp layout test still uses live Tcl and Jim contexts. Keep the recorded SHIPPED setup until the reduced fixtures are verified, with current package membership and baseline flags preserved.

The P4 trial at 6e198117d was backed out. The ledger marks the ten core test IDs that failed when the trial removed the Itcl, SpecTcl, SslicTcl and Expect command modules from the in-tree install. Separate the TclOO role vectors from the generic display assertion. Keep the C7 hint divergence sweep with the shipped catalogue. The attempted public SpecTcl object_class invocation path returned None for valid inputs. A direct public authored callback preserves the original option context and four cases in source, but still needs execution. Grammar ownership depends on the named SurfaceSet lookup in the SpecTcl loader.

P4 fixture follow-up: static display uses Tcl’s installed recipe, which requires the Itcl class descriptor. This applies both to the regex-union test and the display assertion split out of the TclOO layout test. Tcl plus Expect is a reduced-fixture candidate for the loader and three case tests. The document grammar test needs the real SpecTcl, Tcl and SslicTcl contexts. The Tk admission test needs its hosted/ambient controls, the iRules/BPF/SpecTcl closed controls and SpecTcl’s positive option descriptor. Keep SHIPPED for the catalogue-wide C7 and provider sweeps; the smaller fixtures remain subject to separate-process verification.

For the conditional per-spec visibility retirement, link the existing Tk package gate checks and retain the explicit-require contrast in an installed public test. The direct Tcl versus iRules and Tcl 8.4 operator test has a recorded baseline failure, so first verify a passing exclusion control. The private old_available_after_p3 predicate is also called by the spec-query and hint-selection parity tests. Its unrequired_package_delta helper is used independently by the per-environment parity test. Keep these callers’ coverage and record their separate dispositions before removing their fixtures.

The existing package-gate rule checks include `world_policy_gates_package_rows`, `an_unplaced_hosted_package_row_needs_an_explicit_require`, `a_closed_world_require_constrains_across_environments` and `tk_declarations_are_gated_on_the_package_provider`. They use synthetic declarations and compiled environments. Preserve those inputs when placing them. `a_floor_on_the_own_query_leaves_it_the_profiles_own_point` separately covers operator exclusion under the iApps own-point query, with an explicit Tcl 8.6 override. Keep that check alongside the real installed operator comparison before the parity sweep retires.

The named grammar lookup prerequisite landed in `dbce08557`. Its installed loader check is `tcl-spectcl-it/tests/it_4/loader_registry.rs::named_definition_bodies_are_the_installed_definers_grammars`. It is a loader cross-reference outside the registry census. The ten failures from the command-module trial are still historical evidence, and the Itcl, SpecTcl and SslicTcl extraction remains a separate operation.

P4 did not relocate registry tests in dbce08557. In the taint surface survey, the before/after iRules load test is a core registry visibility candidate. Preserve a single comparison through the public query in registry-it. The Tcl/HTTP sink test and Tcl/iRules transform test each exercise separately authored facts. Split their assertions by owner, including the current Tcl string map controls from c9ed12bca. All three are conditional and outside the current execution groups pending fixture verification.

The snapshot fixture trace supports detached registry candidates for the four private cache/interner checks and the public descriptor-coordinate collision check. Use one shared static synthetic descriptor where equality between independent nonempty stores matters, since snapshot keys encode descriptor addresses. The public coordinate collision test already inserts all the descriptors it asserts. Keep the private cold-cache and forced fingerprint checks owner-local, and preserve public hash/key, old-generation and result assertions. These fixture rewrites remain unexecuted.

The cache retirement case has a public installed-harness plan using Arc and Weak ownership. Keep that case isolated so the refcounts are meaningful. The synthetic pruning case uses a detached store and stays beside the private pruning function. The epoch case separates real installation from a detached retirement sweep. Keep each historical baseline result pending replay.

Keep the combined Expect profile membership assertion at `rust/tcl-registry-it/tests/it_3/registry_commands/dialect_membership.rs`. It verifies Expect and Tcl presence plus iRules exclusion in one registry profile. Retain the shipped fixture until a reduced provider set can reproduce all three controls. The Expect descriptor cases moved in P5 remain separate.

R264-G40 groups four category-a registry query cases in `rust/tcl-registry-it/tests/it_2/profile_query_contracts.rs` using the shipped catalogue. The regex cases assert a generic public query over both Tcl and Jim. The other two keep the exact release/profile controls for numeral grammar and selected regsub option filtering. Provider data feeds the queries without adding a dependency to core.

G30 includes the default Tk/idempotent-load check in `rust/tcl-catalogue/tests/shipped_set.rs`. G41 holds one b rewrite in `rust/tcl-dialect-tcl/tests/release_visibility.rs`. Replace the Tcl 9 command lookup with the same five directly constructed Tcl descriptors, then retain all version and F5 filter controls. The six existing library IDs pass both post-P5 modes. Planned fixture changes still need extraction replay.

R264-G42 groups seven paired Tcl and oo::util descriptor assertions in `rust/tcl-registry-it/tests/oo_descriptor_pairs.rs`. The public `Surface::specs` inputs must expose the complete families and both rows for each duplicated name. Key selection by spelling, release gate and package. Neither provider needs to depend on the other. R264-G43 puts two oo::util-only checks in `rust/tcl-lib-oo-util/tests/member_descriptors.rs`. Both proposed targets use direct descriptor fixtures without a surface install. All nine existing direct-fixture unit IDs passed both post-P5 modes.

Keep `qualified_spelling_inherits_the_bare_dialect_and_package_gate` held. It compares the order of a private family constructor with its derived sequence, as well as the public package and release gates. If there is no public ordered observation, record whether that private order has a production reader under item 499 and preserve the gate assertions independently.

R264-G44 groups nine installed public registry contracts. The pinned C source and selected native hooks go to `rust/tcl-registry-it/tests/it_5/native_registration_contracts.rs`, completion and invocation facts to `rust/tcl-registry-it/tests/it_5/invocation_boundaries.rs`, and selected script timing to `rust/tcl-registry-it/tests/it_5/selected_script_timing.rs`. Retain the shipped fixture so Tcl/Jim selection, grammar flags and synthetic refusal controls can be compared in the same registry harness.

R264-G45 proposes five tests in `rust/tcl-registry-it/tests/literal_fold_contracts.rs` without a command-surface install. Preserve both shared utility and registry adapter observations. The private lrange and split wrappers need the corresponding public Tcl descriptor's unversioned callback, since a version-selecting call can change portable output. Carry the local dictionary value fixture and explicit native dialect contexts.

R264-G46 holds three special-variable checks for `rust/tcl-registry-it/tests/special_variable_routes.rs` with the final provider lookup. The current table is static. Keep the original provider/profile controls and verify whether the new collector needs SHIPPED. R264-G47 uses the public Tcl set descriptor and its handle recipe in `rust/tcl-dialect-tcl/tests/set_handle_binding.rs` without an install. R264-G48 keeps the installed zipfs lookup and both compiled release rosters in `rust/tcl-registry-it/tests/it_5/surface_rosters.rs`. All 19 current unit IDs pass the post-P5 baseline in both modes.

R264-G49 retains three installed tests in `rust/tcl-registry-it/tests/it_4/value_transfers/`. Two check the public route from selected Tcl cell or dictionary descriptors to shared plan/evaluation results. The string range test also checks the installed command's declared semantics after its detached evaluation. Preserve the catalogue fixture until a narrower roster reproduces both halves. All three current IDs passed in both post-P5 modes.

Keep the three independent body-role cases held for a provider-by-provider rewrite. The Tcl set/proc zero counts must accompany the fileutil positive count. The structural-body check covers TclOO, Snit and uri. The deferred-body check combines Tcl proc/immediate execution, the iRules when row and generic CommandSpec/SubCommand defaults. Their per-test rows record both the provider destinations and the original registry fixture. Retain the independent controls if split.
