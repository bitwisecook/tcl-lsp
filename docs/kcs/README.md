# KCS index

This folder holds Knowledge-Centered Service (KCS) notes. A KCS note is a
small, searchable answer to one question, written in plain English for a
named audience.

Every KCS note belongs to one of six categories (the templates and the full
rules live in [`STYLE.md`](STYLE.md)):

- **Issue** — "Why is X not working, and how do I fix it?"
- **Q&A** — "What is X?" / "When should I use Y?"
- **How-To** — "How do I do X?"
- **Functionality** — "What does command/feature/tool X do, and how do I
  use it?"
- **Diagnostic** — per-code page for an E/W/S/T/IRULE diagnostic.
- **Optimisation** — per-code page for an O-code optimiser rewrite.

If your content does not fit one of these six categories, you are writing
a design doc. Put it under [`../design/`](../design/README.md) instead.

## How to write a KCS note

Before you start, check the note is worth writing at all. A KCS note has to
change what the reader does. **If a bug is fixed and the only thing anyone
has to do is be on a current build, do not write a note** — that is a
changelog and release-notes entry. A knowledge base full of problems that no
longer exist is worse than a smaller one: a reader who finds such a note
cannot tell a historical fault from a live one. Write the note when
something survives the fix — a version range or restart/setting/cache step
the reader must act on, a boundary that still reports in nearby cases, or a
symptom with several possible causes worth telling apart. See rule 13 in
[`STYLE.md`](STYLE.md).

1. Pick a category and copy the matching template from
   [`templates/`](templates/README.md).
2. Follow the style guide in [`STYLE.md`](STYLE.md).
3. Link the new note from the appropriate section below.
4. Add a cross-link to [`docs/GLOSSARY.md`](../GLOSSARY.md) for any
   complex term you use.

## Issues

- [kcs-issue-the-value-transfers-gate-reports-a-command-name.md](kcs-issue-the-value-transfers-gate-reports-a-command-name.md)
  — `cargo xtask value-transfers` fails on a line that recognises a Tcl
  command by name in a file it holds clean, on a ratcheted file whose
  count of such lines rose, on an unclassified variable-writing command,
  or on a stale inventory, and what each message asks for.
- [kcs-issue-the-registry-axes-gate-reports-a-keyword.md](kcs-issue-the-registry-axes-gate-reports-a-keyword.md)
  — `cargo xtask registry-axes` fails on a line that compares a word the
  registry declares (a command, option, member keyword, clause keyword, or
  special variable) in a file it holds clean, on a ratcheted file whose
  count rose, on a waiver without an axis or an expiry, or on a stale
  ledger, and what each message asks for.
- [kcs-issue-lsp-features-are-missing.md](kcs-issue-lsp-features-are-missing.md)
  — squiggles, hovers, and completions do not appear in VS Code and
  you want to know whether the Tcl Language Server started at all.
- [kcs-issue-sticky-scroll-shows-nothing.md](kcs-issue-sticky-scroll-shows-nothing.md)
  — sticky scroll pins nothing for Tcl files while the extension is
  enabled, even though breadcrumbs and the outline look fine.
- [kcs-issue-a-pack-claimed-file-extension-opens-as-plain-text.md](kcs-issue-a-pack-claimed-file-extension-opens-as-plain-text.md)
  — a file whose extension a SpecTcl pack claims opens as plain text with
  no language server, and what each editor needs before it will treat the
  extension as Tcl.
- [kcs-issue-a-spec-studio-edit-does-not-reach-the-pack-document.md](kcs-issue-a-spec-studio-edit-does-not-reach-the-pack-document.md)
  — the spec studio reports a command written and the Pack DSL pane does not
  change, because the document is a program the studio patches rather than
  rewrites.
- [kcs-issue-parallel-worktree-builds-serve-stale-artefacts.md](kcs-issue-parallel-worktree-builds-serve-stale-artefacts.md)
  — builds in one git worktree fail or pass with artefacts from a
  sibling checkout because the worktrees share one cargo target
  directory.
- [kcs-qa-why-does-tank-reuse-cargo-targets-safely.md](kcs-qa-why-does-tank-reuse-cargo-targets-safely.md)
  — why the trusted Tank runner can retain Cargo targets without mixing
  runner registrations or checkout roots.
- [kcs-issue-smoke-fallback-does-not-match-nextest.md](kcs-issue-smoke-fallback-does-not-match-nextest.md)
  — the manifest-backed Cargo smoke fallback rejects a missing or ambiguous
  ownership row when cargo-nextest is unavailable.
- [kcs-issue-uplevel-injected-variable-is-reported-unset.md](kcs-issue-uplevel-injected-variable-is-reported-unset.md)
  — when a write a helper makes in an outer frame through `uplevel` is
  believed, and when the caller's read still draws W210 or W212.
- [kcs-issue-always-true-condition-in-a-sourced-library-file.md](kcs-issue-always-true-condition-in-a-sourced-library-file.md)
  — I230 says a condition is always true in a library file whose procedure
  is really called with different values from another file.
- [kcs-issue-irule-word-operator-is-not-analysed.md](kcs-issue-irule-word-operator-is-not-analysed.md)
  — an iRules word operator (`contains`, `starts_with`, …) is neither
  folded by `tcl opt` nor reported by the analyser, because the file's
  selected dialect does not recognise the operator.
- [kcs-issue-reconstruct-a-stress-test-failure.md](kcs-issue-reconstruct-a-stress-test-failure.md)
  — a stress-test suite run failed and you want to reconstruct it from
  the `STRESS_FAILURE:` reproduction bundle.
- [kcs-issue-vscode-test-timed-out-on-didopen.md](kcs-issue-vscode-test-timed-out-on-didopen.md)
  — a VS Code extension test timed out draining `didOpen`, and you want to
  tell a wedged server apart from one wedged document.
- [kcs-issue-vscode-test-watchdog-stops-the-suite.md](kcs-issue-vscode-test-watchdog-stops-the-suite.md)
  — distinguish a stalled test, an absolute time ceiling, and an extension
  host that never wrote a heartbeat.
- [kcs-issue-vscode-test-feature-toggle-sampled-once.md](kcs-issue-vscode-test-feature-toggle-sampled-once.md)
  — a feature-toggle test samples the provider once right after disabling it
  and is flaky (or fails deterministically) instead of waiting on the result.

## Q&A

- [kcs-qa-when-must-tclvm-recompile-runtime-bytecode.md](kcs-qa-when-must-tclvm-recompile-runtime-bytecode.md)
  — when embedders can reuse TclVM bytecode after a dialect-profile or compile-
  service replacement, and why live activations fail closed.
- [kcs-qa-which-commands-are-available-in-a-dialect.md](kcs-qa-which-commands-are-available-in-a-dialect.md)
  — how the dialect profile decides command availability (embedded Tcl
  base + the iRules disable list).
- [kcs-qa-when-to-restart-server.md](kcs-qa-when-to-restart-server.md) —
  when (and when not) to restart the Tcl Language Server.
- [kcs-qa-query-vs-grep-vs-rename.md](kcs-qa-query-vs-grep-vs-rename.md) —
  which `f5` verb to pick for filter / find / rename tasks.
- [kcs-qa-what-sets-tcl-colours-in-jetbrains.md](kcs-qa-what-sets-tcl-colours-in-jetbrains.md)
  — the two layers that colour a Tcl file in a JetBrains IDE, and which
  Language Defaults entry each kind of token uses.
- [kcs-qa-tcl-lsp-annotations.md](kcs-qa-tcl-lsp-annotations.md) — which
  `# tcl-lsp:` and `# noqa` comments the analyser understands.
- [kcs-qa-does-the-server-follow-rename-and-interp-alias.md](kcs-qa-does-the-server-follow-rename-and-interp-alias.md)
  — which command-rebinding statements the server follows, and what it
  refuses to guess.
- [kcs-qa-what-does-fix-all-safe-issues-apply.md](kcs-qa-what-does-fix-all-safe-issues-apply.md)
  — the four fix-safety classes, and why "Fix All Safe Issues" applies
  only the provably equivalent ones.
- [kcs-qa-how-tcl-lsp-loads-configuration.md](kcs-qa-how-tcl-lsp-loads-configuration.md)
  — the five places the server reads configuration from, and which
  layer wins when they disagree.
- [kcs-qa-what-config-sections-are-valid.md](kcs-qa-what-config-sections-are-valid.md)
  — the nine INI sections (seven shared plus the location-specific
  `[global]` and `[project]`), their keys, and which values are valid.
- [kcs-qa-how-tcl-parses-lists.md](kcs-qa-how-tcl-parses-lists.md) — how
  Tcl splits a list (and a `proc` / method parameter list) into elements
  on whitespace, and how braces, quotes, and a trailing backslash line
  continuation move those boundaries.
- [kcs-qa-how-are-command-names-resolved.md](kcs-qa-how-are-command-names-resolved.md)
  — which definition a bare, relative, or absolute command name
  dispatches to, and the one shared algorithm every backend conforms to.
- [kcs-qa-how-does-the-wasm-runtime-preserve-byte-arrays.md](kcs-qa-how-does-the-wasm-runtime-preserve-byte-arrays.md)
  — how binary values retain raw bytes while string commands use a Unicode
  view, and why Tcl 8.x and 9 differ when a changed string is converted back.
- [kcs-qa-why-does-file-split-answer-differently-on-tcl-8-and-9.md](kcs-qa-why-does-file-split-answer-differently-on-tcl-8-and-9.md)
  — why a leading `//` or a `~` in a file name splits and joins one way on
  Tcl 8.x and another on Tcl 9.
- [kcs-qa-why-does-a-namespace-variable-behave-differently-on-tcl-8-and-9.md](kcs-qa-why-does-a-namespace-variable-behave-differently-on-tcl-8-and-9.md)
  — why an unqualified variable name inside `namespace eval` reaches a
  global on Tcl 8.x but creates a namespace variable on Tcl 9, which
  commands the rule governs, and how each engine gates it by release.
- [kcs-qa-when-does-a-cross-file-namespace-import-count.md](kcs-qa-when-does-a-cross-file-namespace-import-count.md)
  — when a `namespace export` / `import` / `forget` written in another
  file counts, the two things that prove a run order (`source` exactly,
  `package require` one-sidedly), and the cases where the server stays
  silent instead of guessing.
- [kcs-qa-where-can-i-call-my-next-self-and-link.md](kcs-qa-where-can-i-call-my-next-self-and-link.md)
  — why `link`, `my`, `next`, `nextto`, `self`, and `classvariable` are
  unknown commands outside a `TclOO` method body, which bodies count
  (including why an `apply` lambda does not), and how the fully qualified
  `::oo::Helpers::…` spellings differ.
- [kcs-qa-tcltest-package-support.md](kcs-qa-tcltest-package-support.md) —
  how the server models the `tcltest` package, its `test` / `configure`
  options, and their per-version availability across Tcl 8.4-9.0.
- [kcs-qa-which-files-keep-their-problems.md](kcs-qa-which-files-keep-their-problems.md)
  — which files keep their problems once their editor tab is closed, and
  why a closed file's badge reflects what is on disk rather than an
  unsaved buffer.
- [kcs-qa-why-diagnostics-appear-progressively.md](kcs-qa-why-diagnostics-appear-progressively.md)
  — why a large file's diagnostics arrive in two waves (a fast tier of
  single-file checks, then the complete deep tier), and why W120/W123 are
  held back from the first wave.
- [kcs-qa-tclpkg-manifest-diagnostics.md](kcs-qa-tclpkg-manifest-diagnostics.md)
  — what the editor checks inside a `tclpkg.tcl` package manifest, and
  why its directives no longer draw "Unknown command" warnings.
- [kcs-qa-why-w112-w118-have-no-quick-fix.md](kcs-qa-why-w112-w118-have-no-quick-fix.md)
  — why the trailing-whitespace and line-ending hints stay quick-fix-free:
  the document formatter is the safe, already-existing fix.
- [kcs-qa-what-is-the-c-extension-shim.md](kcs-qa-what-is-the-c-extension-shim.md)
  — what the C extension shim is, when to use it instead of a Tcl hook
  body or a native hook, and why a spec pack can never load one.
- [kcs-qa-why-is-my-pack-hook-dormant.md](kcs-qa-why-is-my-pack-hook-dormant.md)
  — why a workspace spec pack's hook bodies do not run until the editor
  trusts the folder, what keeps working meanwhile, and how to trust the
  workspace in VS Code.
- [kcs-qa-why-does-the-editor-refuse-a-rename.md](kcs-qa-why-does-the-editor-refuse-a-rename.md)
  — which places stop a rename, and what to do about them.
- [kcs-qa-why-was-my-pack-codegen-hook-refused.md](kcs-qa-why-was-my-pack-codegen-hook-refused.md)
  — why a spec pack's `codegen_hook`, `inline_codegen_hook`, or intrinsic
  `semantic_operation` row draws a warning outside a bundled pack or
  without a matching `alias_of`, and why the command still works.
- [kcs-qa-why-was-a-declaration-dropped-from-my-dependencys-pack.md](kcs-qa-why-was-a-declaration-dropped-from-my-dependencys-pack.md)
  — why a spec pack shipped by a dependency loses its `alias_of` or
  `runtime_backing` row unless the package is your own or one your manifest
  requires directly (a Tcl body only if it is your own), and what still works.
- [kcs-qa-when-is-a-proc-parameter-treated-as-a-constant.md](kcs-qa-when-is-a-proc-parameter-treated-as-a-constant.md)
  — when the analyser binds a procedure parameter to a compile-time
  literal from its call sites, which indirect calls (`$cmd args`, callback
  prefixes, `eval`) count as call sites too, and why adding one of them
  makes the folded diagnostics disappear.
- [kcs-qa-where-is-diagnostic-policy-applied.md](kcs-qa-where-is-diagnostic-policy-applied.md)
  — the one policy step below every surface that decides whether a
  diagnostic is shown, hidden, or relabelled, the order its reasons apply
  in, and where a new rule goes.

## How-Tos

- [kcs-howto-reuse-the-workspace-index.md](kcs-howto-reuse-the-workspace-index.md)
  — configure persistence and clear saved workspace and library facts.
- [How do I test SessionDB failover?](kcs-howto-test-sessiondb-failover.md)
  — fail a worker, check survival, and promote a traffic group's peer copies.
- [How do I test `llookup` in an iRule?](kcs-howto-test-irules-llookup.md)
  — build typed pairs and check the result when a value contains spaces.
- [How do I decode BIG-IP TMM instructions?](kcs-howto-decode-bigip-tmm-instructions.md)
  — read opcode bytes, operands, and byte offsets from a TMM instruction stream.

- [kcs-howto-build-and-install-on-an-unsupported-platform.md](kcs-howto-build-and-install-on-an-unsupported-platform.md)
  — build only the native programs or editor integrations needed on a platform
  for which the release installer has no prebuilt binaries.
- [kcs-howto-lock-down-tcl-pkg.md](kcs-howto-lock-down-tcl-pkg.md) — deploy a
  locked-down `tcl pkg` policy for an organisation: a sandbox floor developers
  cannot loosen, registry allow-lists, operator scanning hooks, and gating
  package build scripts.
- [kcs-howto-build-multiplatform-vsix.md](kcs-howto-build-multiplatform-vsix.md)
  — build the universal VS Code `.vsix` that bundles a native server per
  platform, and add a new platform.
- [kcs-howto-use-tcl-lsp-in-the-browser.md](kcs-howto-use-tcl-lsp-in-the-browser.md)
  — run the extension on vscode.dev / github.dev with no binary to install:
  what works there, what stays desktop-only, and the limits on cross-file
  results in a virtual workspace.
- [kcs-howto-add-compiler-pass.md](kcs-howto-add-compiler-pass.md) — add
  a new pass to the compiler pipeline.
- [kcs-howto-array-element-ssa-typing.md](kcs-howto-array-element-ssa-typing.md)
  — the per-element array SSA contract: may-def joins, synthetic-def
  skips, base-keyed policy checks.
- [kcs-howto-work-on-fuzz-findings.md](kcs-howto-work-on-fuzz-findings.md)
  — triage, fix, test, and close a differential-fuzzer finding.
- [kcs-howto-audit-the-analyser-against-c-tcl.md](kcs-howto-audit-the-analyser-against-c-tcl.md)
  — check an analyser finding on real-world Tcl against a reference `tclsh`
  through the server's JSON-RPC, and classify the result.
- [kcs-howto-author-tcl-test-scripts.md](kcs-howto-author-tcl-test-scripts.md)
  — write small Tcl scripts for parser, analysis, and bytecode tests.
- [kcs-howto-author-irule-test-scripts.md](kcs-howto-author-irule-test-scripts.md)
  — write iRule scripts for event-flow and diagnostic tests.
- [kcs-howto-author-screenshot-samples.md](kcs-howto-author-screenshot-samples.md)
  — write sample files and cursor marker comments for screenshots.
- [kcs-howto-manage-tcl-packages.md](kcs-howto-manage-tcl-packages.md)
  — add, install, and lock Tcl package dependencies with tclpkg.
- [kcs-howto-containerise-a-tcl-project.md](kcs-howto-containerise-a-tcl-project.md)
  — generate a Dockerfile that installs Tcl plus the native `tcl` CLI from a
  checksum-verified release asset, and why musl base images cannot carry it.
- [kcs-howto-lint-in-a-container.md](kcs-howto-lint-in-a-container.md)
  — run `tcl lint` and `tcl format` in CI from the published container
  images, without installing anything.
- [kcs-howto-install-with-nix.md](kcs-howto-install-with-nix.md)
  — install the programs and the VS Code extension from the Nix flake.
- [kcs-howto-run-tcltest-bundles.md](kcs-howto-run-tcltest-bundles.md)
  — run the Tcl 9 tcltest files through the bytecode VM, compare against
  reference `tclsh`, and read the parity scoreboard.
- [kcs-howto-run-the-stress-test-suites.md](kcs-howto-run-the-stress-test-suites.md)
  — run the issue #829 robustness stress suites (direct-infrastructure
  and LSP-API) and reconstruct a failure from its reproduction bundle.
- [kcs-howto-suppress-diagnostics.md](kcs-howto-suppress-diagnostics.md)
  — turn a diagnostic, warning, optimisation, or shimmer off inline,
  file-wide, per-project, per-editor, or globally.
- [kcs-howto-exclude-files-from-diagnostics.md](kcs-howto-exclude-files-from-diagnostics.md)
  — turn off all diagnostics for files matching a glob pattern, via
  `[diagnostics] exclude` in `.tcl-lsp.ini` or `config.ini`.
- [kcs-howto-hide-diagnostics-in-diff-views.md](kcs-howto-hide-diagnostics-in-diff-views.md)
  — hide Tcl diagnostics in VS Code diff and compare editors with
  `tclLsp.suppressDiagnosticsInDiffEditors`.
- [kcs-howto-highlight-tcl-in-git-and-review-views.md](kcs-howto-highlight-tcl-in-git-and-review-views.md)
  — get Tcl highlighting in Git revisions and merge-request views without
  duplicate navigation results, with `tclLsp.viewOnlySchemes`.
- [kcs-howto-configure-project-entry-points.md](kcs-howto-configure-project-entry-points.md)
  — stop W120 warnings in files loaded by an entry file, via the
  automatic `source` graph or a manual `entryPoints` list.
- [kcs-howto-bind-sublime-tcl-commands.md](kcs-howto-bind-sublime-tcl-commands.md)
  — add keyboard shortcuts for the Tcl package's commands in Sublime
  Text using the bundled example keymap.
- [kcs-howto-annotate-commands-with-stubs.md](kcs-howto-annotate-commands-with-stubs.md)
  — declare third-party Tcl commands (sqlite `eval`, vendor builtins,
  factory-created instance commands) so the call graph, arity checker,
  and trait inferencer understand them.
- [kcs-howto-create-command-specs-without-rust.md](kcs-howto-create-command-specs-without-rust.md)
  — describe your own package's commands as a SpecTcl pack or in the
  Command Spec Studio, and propose them for the shipped registry
  without writing any Rust.
- [kcs-howto-write-a-tclspec-pack.md](kcs-howto-write-a-tclspec-pack.md)
  — the SpecTcl pack quickstart: the minimal `.tclspec` shape, the
  three discovery tiers, validation, and how the running server picks
  a saved pack up.
- [kcs-howto-declare-an-option-effect-in-a-tclspec-pack.md](kcs-howto-declare-an-option-effect-in-a-tclspec-pack.md)
  — give an option a semantic effect (disables or selects an axis value,
  suppresses a role, reserves trailing words, or ends option parsing), the
  family that groups options over one axis, and the worked `subst`
  example.
- [spectcl/kcs-howto-declare-an-evaluator-for-a-pack-command.md](spectcl/kcs-howto-declare-an-evaluator-for-a-pack-command.md)
  — give a pack command a computed answer: the `semantics` / `evaluate` /
  `facts` statements, the `-implementation` block's four rows, the body
  verbs, and what a declaration must avoid to stay a pure function of its
  own inputs.
- [kcs-howto-author-a-sslictcl-declaration.md](kcs-howto-author-a-sslictcl-declaration.md)
  — write a `.sslictcl` TLS declaration with the editor's help: how the
  document is recognised, what completion offers at each level, and how to
  read the loader's `SSLIC` diagnostics.
- [kcs-howto-scope-an-ambient-package-to-one-dialect.md](kcs-howto-scope-an-ambient-package-to-one-dialect.md)
  — say a library is ambient under one of a pack's environments and not
  another, with an `environment { ambient … }` row and a shared version
  variable.
- [kcs-howto-declare-the-script-encoding.md](kcs-howto-declare-the-script-encoding.md)
  — declare the encoding your Tcl reads scripts in (`tclLsp.sourceEncoding`,
  `--source-encoding`), so values computed from non-ASCII text are exact for a
  Tcl 8.x target.
- [kcs-howto-declare-a-package-a-binary-extension-loads.md](kcs-howto-declare-a-package-a-binary-extension-loads.md)
  — tell the server that a compiled `.dll` / `.so` extension brings Tk (or
  any other package) up from its C `Init`, so the Tk completions, hover and
  checks switch on without a `package require Tk` in the source.
- [kcs-howto-describe-a-c-extension.md](kcs-howto-describe-a-c-extension.md)
  — describe a compiled Tcl extension's commands from its C source and a
  sandboxed `package require` with `tcl spec import --c-source` and
  `--probe`, each row at the conservative default for native code and
  carrying its provenance, and narrow what you know.
- [kcs-howto-derive-version-ranges-from-releases.md](kcs-howto-derive-version-ranges-from-releases.md)
  — derive `introduced_version` / `retired_version` facts from several
  package releases with `tcl spec import`, read the evidence header it
  writes, and the offline `git archive` fallback when there is no
  network.
- [kcs-howto-add-command-registry-package.md](kcs-howto-add-command-registry-package.md)
  — add first-class registry support for a Tcl package (sqlite3,
  tcllib, etc.) so the shipped distribution recognises its commands
  with hover docs, completion, arity checks, and side-effect
  classification.
- [kcs-howto-readdress-virtuals-with-query.md](kcs-howto-readdress-virtuals-with-query.md)
  — bulk-readdress virtual servers into a new subnet with `f5 query`.
- [kcs-howto-migrate-partition-with-query.md](kcs-howto-migrate-partition-with-query.md)
  — move every object from one partition into another, including
  route-domain transforms.
- [kcs-howto-compose-query-streams.md](kcs-howto-compose-query-streams.md)
  — filter and transform streams of BIG-IP objects with `select`,
  `map`, `any`, `all`, `sort`, `unique`, and friends.
- [kcs-howto-audit-config-with-query.md](kcs-howto-audit-config-with-query.md)
  — audit a config for orphans, naming-convention violations, port
  policy, partition leaks, and pool-member sanity using `f5 query`.
- [kcs-howto-audit-server-certs-with-query.md](kcs-howto-audit-server-certs-with-query.md)
  — compare the certificate each virtual is serving with the PEM you
  expect, and find devices where a cert push failed.
- [kcs-howto-reproduce-http-monitor-with-query.md](kcs-howto-reproduce-http-monitor-with-query.md)
  — reproduce an `ltm monitor http(s)` from your laptop, honouring
  the 5,120-byte response-check ceiling (F5 KB K3451) so the
  result matches what the device sees.
- [kcs-howto-verify-migration-before-after-with-query.md](kcs-howto-verify-migration-before-after-with-query.md)
  — verify a migration before/after straight from two UCS files:
  config parity (IPs, self-IP lockdowns, monitors, certs) with a
  match column, plus live probes that prove the VIPs still listen,
  serve the same cert, and answer `GET /` the same way.
- [kcs-howto-read-encrypted-ucs-archives.md](kcs-howto-read-encrypted-ucs-archives.md)
  — run any `f5` verb against a passphrase-protected UCS (`tmsh save
  sys ucs ... passphrase`); supply the passphrase via
  `F5_UCS_PASSPHRASE` or a secure prompt (`extract` / `convert` add
  `--passphrase-env` / `--no-passphrase-prompt`).
- [kcs-howto-cross-config-transforms-with-query.md](kcs-howto-cross-config-transforms-with-query.md)
  — compose multi-step transformations (rename + readdress + policy
  edit) across the config in one `;`-separated query.
- [kcs-howto-rewrite-pool-refs-in-irules.md](kcs-howto-rewrite-pool-refs-in-irules.md)
  — rename a pool everywhere, including inside iRule bodies.
- [kcs-howto-find-objects-by-query.md](kcs-howto-find-objects-by-query.md)
  — filter BIG-IP objects by arbitrary property predicates.
- [kcs-tcl-corner-cases.md](kcs-tcl-corner-cases.md)
  — which spellings of a variable reference real Tcl 9 accepts, and what
  each one resolves to.

## Functionality (commands, features, and tools)

Per-feature KCS notes live under [`features/`](features/README.md), including
[BIG-IP CVE applicability with VEX](features/kcs-feature-bigip-vex.md).
The `help` subcommand, the MCP `help` tool, and the VS Code `/help`
chat command all read these files at runtime to build their feature
catalogues.

## Compiler fact contracts

Notes about a change to a **compiler fact** — something an analyser pass,
diagnostic, or downstream tool reads from the compiler and used to be able
to assume was fixed for the life of the process, and no longer can — live
under [`compiler/`](compiler/README.md).

- [kcs-qa-is-the-command-registry-fixed-at-compile-time.md](compiler/kcs-qa-is-the-command-registry-fixed-at-compile-time.md)
  — why the command registry the analyser consults is no longer fixed at
  compile time now that SpecTcl packs can load at runtime, and what that
  means for W002/W123 and any consumer that memoises "is this command
  known".
- [kcs-qa-what-does-a-value-transfer-declaration-say.md](compiler/kcs-qa-what-does-a-value-transfer-declaration-say.md)
  — where the constant-propagation pass learns what a command computes and
  which variables it writes: the registry's three-state `semantics`
  declaration, what is derived from a descriptor, and why no command name
  belongs in the compiler for it.
- [kcs-qa-why-does-a-constant-fold-depend-on-the-dialect.md](compiler/kcs-qa-why-does-a-constant-fold-depend-on-the-dialect.md)
  — why `incr` of `010` or `string range … 010 end` folds to one value
  under Tcl 8.6, another under 9.0, and not at all under a vendor dialect:
  the direct route runs the shared core under the target's release, and a
  profile naming no release gets only the answer every release gives.
- [kcs-qa-why-does-a-regexp-sometimes-not-fold.md](compiler/kcs-qa-why-does-a-regexp-sometimes-not-fold.md)
  — why a literal pattern against a proven subject can still answer
  `overdefined`: the engine's typed `Matched`/`NoMatch`/`Stopped` result,
  why a `Stopped` search declines rather than folds to no-match, and the
  compile and cache budgets that bound the work before it starts.
- [kcs-qa-why-does-a-renamed-command-stop-folding.md](compiler/kcs-qa-why-does-a-renamed-command-stop-folding.md)
  — why `incr n` stops folding once the file defines `proc incr` or renames
  `incr`: the lattice evaluates a command only while the module's own
  bindings prove its name means the builtin, in the editor and on the
  command line alike.

## Diagnostics and optimisations (per-code pages)

164 per-code KCS notes live under [`codes/`](codes/README.md) — 133
diagnostic pages (E, W, S, T, and IRULE families) and 31 optimisation
pages (O family). Each page follows the diagnostic or optimisation
template, tags the compiler pass that produces it, explains in plain
English why the check exists, shows a triggering example and the fix,
and links to the [glossary](../GLOSSARY.md) and the relevant
[compiler design doc](../design/compiler/README.md).

## Templates

- [templates/README.md](templates/README.md) — index of the six KCS
  templates.

## Style guide

- [STYLE.md](STYLE.md) — the full KCS style guide with worked examples.

## Where technical documentation lives

Design docs, contracts, interfaces, data-structure references, and
architecture narratives live under [`../design/`](../design/README.md).
The [glossary](../GLOSSARY.md) is the single source of truth for complex
terms.
