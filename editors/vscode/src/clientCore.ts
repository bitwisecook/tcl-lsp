// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

/**
 * The parts of the language client both entry points share.
 *
 * `extension.ts` is the **node** entry (`main`): it runs the native
 * `tcl-lsp-server` binary over stdio. `extensionBrowser.ts` is the **browser**
 * entry (`browser`): it runs the same `LspService<Backend>` compiled to wasm in
 * a Web Worker. Everything in this module is platform-neutral — it imports
 * `vscode` and the language client's *common* API surface
 * (`vscode-languageclient`, which resolves to `lib/common/api`), never
 * `vscode-languageclient/node`, `vscode-languageclient/browser`, or a node
 * builtin — so the browser bundle can take it verbatim.
 *
 * Dialect labels and language-id tables are not here: they are generated,
 * `vscode`-free modules both entries import directly — `./chat/dialectCatalog`
 * (the selectable environments, from `cargo xtask gen-ai-diagnostics`) and
 * `./languageIds` (`cargo xtask gen-editor-extensions`).
 */

import { Range, Uri, workspace, WorkspaceEdit } from "vscode";
import type { Disposable, Location, LocationLink, TextEdit } from "vscode";
import type { BaseLanguageClient, LanguageClientOptions } from "vscode-languageclient";
import type { DiffDiagnosticsSuppressor } from "./diffAnalysis";
import { TCL_LANGUAGE_IDS } from "./languageIds";
import { provideSourceCodeActions } from "./codeActionSource";

// The dialect a document is analysed under when nothing selects another: the
// generated copy of `tcl_dialect::model::DEFAULT_ENVIRONMENT_ID`.
export { DEFAULT_DIALECT } from "./chat/dialectCatalog";

/**
 * Whether any settings layer sets `tclLsp.dialect` for `scopeUri`.
 *
 * The setting's default is the built-in dialect, so VS Code answers with it
 * whether or not anyone chose it. Sent anyway, it would outrank a dialect in
 * the user's `config.ini` and read as the user's own choice (in an issue
 * report, for one), so the configuration sync leaves it out unless it is set.
 */
export function dialectConfigured(scopeUri: string | undefined): boolean {
  const scope = scopeUri ? Uri.parse(scopeUri) : undefined;
  const set = workspace.getConfiguration("tclLsp", scope).inspect<string>("dialect");
  return [
    set?.globalValue,
    set?.workspaceValue,
    set?.workspaceFolderValue,
    set?.globalLanguageValue,
    set?.workspaceLanguageValue,
    set?.workspaceFolderLanguageValue,
  ].some((value) => value !== undefined);
}

/**
 * The editor's Workspace Trust state, as the server reads it.
 *
 * Sent as `initializationOptions.workspaceTrust` at every start, and pushed as
 * a **top-level** `workspaceTrust` in `workspace/didChangeConfiguration` when
 * the user grants trust ({@link registerWorkspaceTrustGrant}). Never a
 * `tclLsp` setting: the configuration sync sends that section from every
 * settings layer, the workspace's own `.vscode/settings.json` among them, so
 * an untrusted workspace could claim trust through it. In an untrusted
 * workspace the server installs a spec pack's declarative facts but runs none
 * of its hook bodies (docs/design/registry/spec-packs.md, "Workspace trust").
 */
export function workspaceTrustState(): "trusted" | "untrusted" {
  return workspace.isTrusted ? "trusted" : "untrusted";
}

/**
 * Tell the server when the user grants Workspace Trust, so a workspace pack's
 * hook bodies start running without a restart.
 *
 * Registered before `client.start()`: a grant during start-up is sent once
 * the connection is up (the client holds a notification until then), and the
 * `initializationOptions` of any later restart read the state afresh. VS Code
 * never withdraws trust within a session — that reloads the window, and the
 * server starts again with the new state.
 *
 * A client that is not running (the server exited, or the extension is
 * shutting down) rejects the notification. That rejection is handled here
 * rather than left unhandled: the next start reads the state afresh, so
 * nothing is lost by dropping it.
 */
export function registerWorkspaceTrustGrant(client: BaseLanguageClient): Disposable {
  return workspace.onDidGrantWorkspaceTrust(() => {
    client
      .sendNotification("workspace/didChangeConfiguration", {
        settings: { workspaceTrust: workspaceTrustState() },
      })
      .catch(() => {
        // Not running: the next start's `initializationOptions` carry the grant.
      });
  });
}

// LSP wire types, for the server commands that answer with an edit of their own
// rather than through a protocol request (the BIG-IP partition rename).

export interface LspPosition {
  line: number;
  character: number;
}

export interface LspRange {
  start: LspPosition;
  end: LspPosition;
}

export interface LspTextEdit {
  range: LspRange;
  newText?: string;
  new_text?: string;
}

export interface LspTextDocumentEdit {
  textDocument: { uri: string; version: number | null };
  edits: LspTextEdit[];
}

export interface LspWorkspaceEdit {
  changes?: Record<string, LspTextEdit[]>;
  documentChanges?: LspTextDocumentEdit[];
}

/** The version an open document is at, or `undefined` when it is not open. */
export type OpenDocumentVersion = (uri: string) => number | undefined;

function openDocumentVersion(uri: string): number | undefined {
  return workspace.textDocuments.find((document) => document.uri.toString() === uri)?.version;
}

function replaceAll(workspaceEdit: WorkspaceEdit, uriString: string, textEdits: LspTextEdit[]) {
  const uri = Uri.parse(uriString);
  for (const textEdit of textEdits) {
    const newText = textEdit.newText ?? textEdit.new_text;
    if (newText === undefined) {
      continue;
    }
    workspaceEdit.replace(
      uri,
      new Range(
        textEdit.range.start.line,
        textEdit.range.start.character,
        textEdit.range.end.line,
        textEdit.range.end.character,
      ),
      newText,
    );
  }
}

/**
 * Convert a server-supplied workspace edit into one VS Code can apply.
 *
 * A versioned `documentChanges` entry was computed against that exact
 * document version, so it converts only while the open document is still at
 * it; otherwise the whole edit is refused with `undefined`. Unversioned
 * `changes` carry no such precondition and convert as they always did.
 */
export function workspaceEditFromLsp(
  edit: LspWorkspaceEdit,
  versionOf: OpenDocumentVersion = openDocumentVersion,
): WorkspaceEdit | undefined {
  const workspaceEdit = new WorkspaceEdit();
  for (const change of edit.documentChanges ?? []) {
    const expected = change.textDocument.version;
    if (expected !== null && versionOf(change.textDocument.uri) !== expected) {
      return undefined;
    }
    replaceAll(workspaceEdit, change.textDocument.uri, change.edits);
  }
  for (const [uriString, textEdits] of Object.entries(edit.changes ?? {})) {
    replaceAll(workspaceEdit, uriString, textEdits);
  }
  return workspaceEdit;
}

/**
 * Map from feature toggle key to the VS Code editor setting it inherits from.
 * Features not listed here default to true when null.
 */
export const FEATURE_EDITOR_DEFAULTS: Record<string, () => boolean> = {
  hover: () => {
    const v = workspace.getConfiguration("editor").get<string | boolean>("hover.enabled", true);
    return v !== "off" && v !== false;
  },
  semanticTokens: () => {
    const v = workspace
      .getConfiguration("editor")
      .get<boolean | string>("semanticHighlighting.enabled", true);
    return v !== false; // "configuredByTheme" and true both resolve to enabled
  },
  // Deliberately NOT inherited from `editor.folding`. Vanilla
  // VS Code's sticky-scroll model provider calls
  // `FoldingController.getFoldingRangeProviders` unconditionally — it never
  // reads `EditorOption.folding` — so a user who has switched the folding UI
  // off in vanilla VS Code still gets provider-based sticky scroll.
  // Inheriting `editor.folding` here would give that same user's Tcl files
  // NO folding ranges at all; since VS Code >=1.105 treats an empty
  // folding-range array as a *terminal* sticky model (only null/undefined
  // falls through to the indentation heuristic), that would silently kill
  // sticky scroll for every Tcl file — a divergence from platform semantics.
  // Folding stays on unless a user explicitly sets
  // `tclLsp.features.folding: false`.
  folding: () => true,
  signatureHelp: () =>
    workspace.getConfiguration("editor").get<boolean>("parameterHints.enabled", true),
  // Inlay hints split into two opt-in families, both off unless the user
  // explicitly enables them (they do not inherit editor.inlayHints.enabled).
  inlayTypeHints: () => false,
  inlayParameterHints: () => false,
  documentHighlight: () => {
    const v = workspace
      .getConfiguration("editor")
      .get<string | boolean>("occurrencesHighlight", "singleFile");
    return v !== "off" && v !== false;
  },
  codeLens: () => workspace.getConfiguration("editor").get<boolean>("codeLens", true),
  linkedEditingRange: () =>
    workspace.getConfiguration("editor").get<boolean>("linkedEditing", false),
  // Opt-in, off unless the user explicitly enables them — same rationale as
  // the inlay-hint families above. Without an entry here, an unset (null)
  // value falls through resolveFeatureToggle's "no resolver -> true" default,
  // which silently turns on workspace-wide cross-file scanning / XC100-301
  // translatability lints for every user who has never touched the setting.
  xcDiagnostics: () => false,
  crossFileResolution: () => false,
};

/**
 * The VS Code editor settings a feature toggle inherits from, so a change to
 * one can be re-pushed to the server.
 *
 * `editor.folding` is deliberately absent: `features.folding` does not
 * inherit it, so changing it has nothing to re-push.
 */
export const EDITOR_SETTINGS_AFFECTING_FEATURES = [
  "editor.hover.enabled",
  "editor.semanticHighlighting.enabled",
  "editor.parameterHints.enabled",
  "editor.inlayHints.enabled",
  "editor.occurrencesHighlight",
  "editor.codeLens",
  "editor.linkedEditing",
];

/**
 * Resolve a tri-state feature toggle (boolean | null) to a concrete boolean.
 * When the user has not set an explicit value (null), the toggle inherits
 * from the corresponding VS Code editor setting where applicable, or
 * defaults to true.
 */
export function resolveFeatureToggle(key: string, value: boolean | null): boolean {
  if (typeof value === "boolean") return value;
  const resolver = FEATURE_EDITOR_DEFAULTS[key];
  return resolver ? resolver() : true;
}

/**
 * Read all tclLsp.features.* settings and resolve null values to concrete
 * booleans using VS Code editor globals.
 */
export function resolveAllFeatureToggles(): Record<string, boolean> {
  const features = workspace.getConfiguration("tclLsp.features");
  const resolved: Record<string, boolean> = {};
  for (const key of Object.keys(FEATURE_EDITOR_DEFAULTS)) {
    const val = features.get<boolean | null>(key, null);
    resolved[key] = resolveFeatureToggle(key, val);
  }
  return resolved;
}

/**
 * The URI schemes the desktop host serves Tcl documents on.
 *
 * The browser host passes {@link ANY_SCHEME} instead: a web workspace lives on
 * whatever scheme its filesystem provider registered (`vscode-vfs` on
 * github.dev, `vscode-test-web` under `@vscode/test-web`, `memfs`, …), there is
 * no enumerable list of them, and a selector pinned to `file` matches nothing
 * at all there. The failure is quiet: the server answers every request put to
 * it directly, while the editor shows no tokens and no diagnostics, because no
 * provider was ever registered for the document.
 */
export const DESKTOP_DOCUMENT_SCHEMES = ["file", "untitled"] as const;

/**
 * The `tclLsp.viewOnlySchemes` setting: URI schemes other extensions use to
 * show Tcl that is not part of the workspace — a Git revision (`git`), a
 * merge-request diff (`gl-review`), a remote file (`gitlab-remote`), and so on.
 *
 * The desktop client attaches to them so they get semantic highlighting and
 * hover, but drops their diagnostics, and navigation from the workspace never
 * lands in them. `file` and `untitled` are the workspace itself and are ignored
 * here, so a mistyped entry cannot silence the real files' diagnostics.
 * Schemes are case-insensitive and VS Code spells them in lower case, so the
 * entries are lower-cased to match.
 */
function viewOnlySchemes(): string[] {
  const configured = workspace.getConfiguration("tclLsp").get<unknown>("viewOnlySchemes", []);
  const desktop: readonly string[] = DESKTOP_DOCUMENT_SCHEMES;
  return Array.isArray(configured)
    ? configured
        .filter((s): s is string => typeof s === "string")
        .map((s) => s.toLowerCase())
        .filter((s) => !desktop.includes(s))
    : [];
}

/**
 * Whether `uri` is a view-only document other than `origin`.
 *
 * The server keeps views out of its workspace index (it is told the schemes
 * in `initializationOptions.viewOnlySchemes`); this filter also covers a
 * server that does not, and requests that reach a view directly. Navigation
 * keeps results inside the view the request came from.
 */
function isForeignView(uri: Uri, origin: Uri | undefined, schemes: readonly string[]) {
  return schemes.includes(uri.scheme) && uri.toString() !== origin?.toString();
}

type NavigationTarget = Location | LocationLink;

/** Drop foreign views from a definition / references style answer. */
export function dropForeignViews<R extends NavigationTarget | NavigationTarget[]>(
  result: R | null | undefined,
  origin?: Uri,
  schemes: readonly string[] = viewOnlySchemes(),
): R | undefined {
  const foreign = (t: NavigationTarget) =>
    isForeignView("targetUri" in t ? t.targetUri : t.uri, origin, schemes);
  if (!result) {
    return undefined;
  }
  if (Array.isArray(result)) {
    return result.filter((t) => !foreign(t)) as R;
  }
  return foreign(result as NavigationTarget) ? undefined : result;
}

/**
 * Drop rename edits aimed at foreign views, which are read-only anyway. The
 * edit is changed in place so its file operations and metadata survive.
 * `set(uri, [])` appends nothing; only a missing edit list removes the URI's
 * text edits, which the typings do not admit.
 */
function dropForeignEdits(edit: WorkspaceEdit | null | undefined, origin: Uri) {
  const schemes = viewOnlySchemes();
  for (const [uri] of edit?.entries() ?? []) {
    if (isForeignView(uri, origin, schemes)) {
      edit?.set(uri, undefined as unknown as TextEdit[]);
    }
  }
  return edit;
}

/**
 * Match Tcl documents on any URI scheme.
 *
 * Spelled `null` rather than `undefined` on purpose: `undefined` is exactly
 * what re-triggers a default parameter, so an explicit "no scheme filter"
 * argument would silently become the desktop list.
 */
export const ANY_SCHEME = null;

/**
 * The `LanguageClientOptions` both transports use.
 *
 * Nothing here is transport-specific: the configuration synchronisation and the
 * middleware are the same whether the server is a native binary on stdio or a
 * wasm module in a Web Worker. Only the document selector's *scheme* filter
 * differs — see {@link DESKTOP_DOCUMENT_SCHEMES}.
 */
export function buildClientOptions(
  diffSuppressor: DiffDiagnosticsSuppressor,
  // Read once: the selector is fixed for the client's lifetime, so a changed
  // `tclLsp.viewOnlySchemes` needs a window reload (extension.ts offers one).
  schemes: readonly string[] | typeof ANY_SCHEME = [
    ...DESKTOP_DOCUMENT_SCHEMES,
    ...viewOnlySchemes(),
  ],
): LanguageClientOptions {
  return {
    documentSelector: [
      ...[...TCL_LANGUAGE_IDS].flatMap((language) =>
        schemes ? schemes.map((scheme) => ({ scheme, language })) : [{ language }],
      ),
    ],
    // A function, so every start — the first and each restart — reads the
    // trust state as it is then. `viewOnlySchemes` keeps the server from
    // indexing views, so an old revision's procs never reach the workspace's
    // own diagnostics.
    initializationOptions: () => ({
      workspaceTrust: workspaceTrustState(),
      viewOnlySchemes: viewOnlySchemes(),
    }),
    synchronize: {
      configurationSection: "tclLsp",
      // No `fileEvents` watchers here on purpose. The server registers
      // `workspace/didChangeWatchedFiles` dynamically at `initialized`, naming
      // its own extension set (case-folded per character, so `UPPER.TCL` is
      // watched on Linux too) plus `**/.tcl-lsp.ini` for the layered-settings
      // live-reload. Duplicating that list here would give two sources of
      // truth that can drift — the client list was missing `.exp` and
      // `.apl` — and would make every watched change arrive twice.
    },
    middleware: {
      provideCodeActions: provideSourceCodeActions,
      handleDiagnostics: (uri, diagnostics, next) =>
        diffSuppressor.handleDiagnostics(uri, diagnostics, next),
      provideDefinition: async (document, position, token, next) =>
        dropForeignViews(await next(document, position, token), document.uri),
      provideDeclaration: async (document, position, token, next) =>
        dropForeignViews(await next(document, position, token), document.uri),
      provideTypeDefinition: async (document, position, token, next) =>
        dropForeignViews(await next(document, position, token), document.uri),
      provideImplementation: async (document, position, token, next) =>
        dropForeignViews(await next(document, position, token), document.uri),
      provideReferences: async (document, position, options, token, next) =>
        dropForeignViews(await next(document, position, options, token), document.uri),
      provideRenameEdits: async (document, position, newName, token, next) =>
        dropForeignEdits(await next(document, position, newName, token), document.uri),
      provideWorkspaceSymbols: async (query, token, next) => {
        const schemes = viewOnlySchemes();
        return (await next(query, token))?.filter(
          (s) => !isForeignView(s.location.uri, undefined, schemes),
        );
      },
      provideCallHierarchyIncomingCalls: async (item, token, next) => {
        const schemes = viewOnlySchemes();
        return (await next(item, token))?.filter(
          (c) => !isForeignView(c.from.uri, item.uri, schemes),
        );
      },
      provideCallHierarchyOutgoingCalls: async (item, token, next) => {
        const schemes = viewOnlySchemes();
        return (await next(item, token))?.filter(
          (c) => !isForeignView(c.to.uri, item.uri, schemes),
        );
      },
      provideTypeHierarchySupertypes: async (item, token, next) =>
        dropForeignViews(await next(item, token), item.uri),
      provideTypeHierarchySubtypes: async (item, token, next) =>
        dropForeignViews(await next(item, token), item.uri),
      workspace: {
        // Pull path: server requests configuration via workspace/configuration
        // for each workspace folder (plus an unscoped fallback request).
        // The default LanguageClient implementation honours scopeUri and
        // returns the folder's effective settings; we resolve null feature
        // toggles to booleans and drop the defaults the server must not take
        // for a choice.
        configuration: async (params, token, next) => {
          const result = await next(params, token);
          if (Array.isArray(result)) {
            for (let i = 0; i < params.items.length; i++) {
              const section = params.items[i].section;
              if (section === "tclLsp" && result[i] && typeof result[i] === "object") {
                const settings = result[i] as Record<string, unknown>;
                if (!dialectConfigured(params.items[i].scopeUri)) {
                  delete settings.dialect;
                }
                const features = settings.features;
                if (features && typeof features === "object") {
                  const feat = features as Record<string, unknown>;
                  for (const [key, val] of Object.entries(feat)) {
                    if (val === null || val === undefined) {
                      feat[key] = resolveFeatureToggle(key, null);
                    }
                  }
                }
                // `null` means the command exclusion list was not configured
                // in VS Code. Drop it so a lower-priority config.ini layer can
                // supply the list; an explicit `[]` remains meaningful and
                // clears that lower layer for this scope.
                const signatureHelp = settings.signatureHelp;
                if (signatureHelp && typeof signatureHelp === "object") {
                  const signature = signatureHelp as Record<string, unknown>;
                  if (
                    signature.disabledCommands === null ||
                    signature.disabledCommands === undefined
                  ) {
                    delete signature.disabledCommands;
                  }
                }
                // `diagnostics.genericVariablePatterns` defaults to `[]`, but the
                // server distinguishes "absent → built-in IRULE4002 patterns"
                // from "explicit empty list → disable the check". Drop the empty
                // default so an unconfigured workspace keeps the defaults (the
                // JetBrains client omits it the same way).
                const diagnostics = settings.diagnostics;
                if (diagnostics && typeof diagnostics === "object") {
                  const diag = diagnostics as Record<string, unknown>;
                  if (
                    Array.isArray(diag.genericVariablePatterns) &&
                    diag.genericVariablePatterns.length === 0
                  ) {
                    delete diag.genericVariablePatterns;
                  }
                  // Same absent-vs-empty distinction for `diagnostics.exclude`:
                  // a folder answering with the explicit `[]` default would
                  // *replace* an exclude list configured at another layer
                  // (global config file, user settings) with "exclude nothing".
                  if (Array.isArray(diag.exclude) && diag.exclude.length === 0) {
                    delete diag.exclude;
                  }
                }
              }
            }
          }
          return result;
        },
        // Push path is intentionally NOT overridden.  The default
        // LanguageClient behaviour sends an empty didChangeConfiguration
        // notification when settings change, and the server then pulls
        // per-folder via workspace/configuration — that's what we want for
        // multi-folder workspaces.  A custom push that reads
        // workspace.getConfiguration("tclLsp") without a scopeUri would
        // clobber per-folder settings with the workspace-merged value.
      },
    },
  };
}
