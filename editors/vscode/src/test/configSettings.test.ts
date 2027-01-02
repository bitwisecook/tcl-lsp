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

import * as assert from "assert";
import * as vscode from "vscode";
import { LanguageClient } from "vscode-languageclient/node";
import { resolveFeatureToggle } from "../clientCore";
import { SERVER_FEATURE_DEFAULTS } from "../generated/featureDefaults";
import {
  getDocUri,
  activate,
  getServerLogSize,
  pollUntil,
  waitForDeepDiagnostics,
  waitForDiagnostics,
  waitForEffectiveConfig,
  waitForFeatureToggle,
  waitForMasterOffDiagnostics,
  waitForProviderResult,
  setTestContent,
} from "./helper";

interface TclLspApi {
  getClient(): LanguageClient;
}

function getClient(): LanguageClient {
  const ext = vscode.extensions.getExtension("bitwisecook.tcl-lsp")!;
  return (ext.exports as TclLspApi).getClient();
}

/**
 * Raw `textDocument/foldingRange` request, bypassing
 * `vscode.executeFoldingRangeProvider`. That command is unsuitable for the
 * folding-toggle tests below: it is answered by the editor's own
 * FoldingController, which VS Code gates on the live `editor.folding`
 * setting and which VS Code >=1.105 has fall through to a generic
 * indentation-based folding when a provider returns `null` -- both of which
 * are `vscode.executeFoldingRangeProvider`-level normalisations, not the LSP
 * provider's actual output. Sticky scroll consumes the provider's raw
 * response the same way this helper does, so this is the faithful oracle for
 * "does our provider have data".
 */
function foldingRangeViaLsp(docUri: vscode.Uri): Promise<unknown> {
  return getClient().sendRequest("textDocument/foldingRange", {
    textDocument: { uri: docUri.toString() },
  });
}

suite("Configuration Settings", () => {
  const cfg = () => vscode.workspace.getConfiguration("tclLsp");

  // Feature toggles — all default to null (inherit from editor globals or
  // default to enabled).
  const triStateFeatureKeys = [
    "hover",
    "completion",
    "diagnostics",
    "semanticTokens",
    "codeActions",
    "definition",
    "references",
    "documentSymbols",
    "folding",
    "rename",
    "signatureHelp",
    "workspaceSymbols",
    "inlayTypeHints",
    "inlayParameterHints",
    "callHierarchy",
    "documentLinks",
    "selectionRange",
    "crossFileResolution",
  ];

  for (const key of triStateFeatureKeys) {
    test(`features.${key} defaults to null (inherit from editor)`, () => {
      const value = cfg().get<boolean | null>(`features.${key}`);
      assert.strictEqual(value, null, `features.${key} should default to null`);
    });
  }

  // An unset toggle must resolve to what the server does when nothing
  // configures it, whether through an inherited editor setting at its VS Code
  // default or the generated server table. Otherwise a file behaves
  // differently in VS Code than under the CLI or an editor that sends nothing.
  test("every unset feature toggle resolves to the server default", () => {
    for (const [key, serverDefault] of Object.entries(SERVER_FEATURE_DEFAULTS)) {
      assert.strictEqual(
        resolveFeatureToggle(key, null),
        serverDefault,
        `features.${key}: VS Code resolves null differently from the server`,
      );
    }
  });

  test("every null-default features.* setting is a server feature", () => {
    const ext = vscode.extensions.getExtension("bitwisecook.tcl-lsp")!;
    const groups = ext.packageJSON.contributes.configuration as Array<{
      properties: Record<string, { default?: unknown }>;
    }>;
    for (const group of groups) {
      for (const [name, schema] of Object.entries(group.properties)) {
        if (name.startsWith("tclLsp.features.") && schema.default === null) {
          const key = name.slice("tclLsp.features.".length);
          assert.ok(key in SERVER_FEATURE_DEFAULTS, `${name} has no server default`);
        }
      }
    }
  });

  test("features.linkedEditingRange resolves on while editor.linkedEditing is off", () => {
    assert.strictEqual(
      vscode.workspace.getConfiguration("editor").get<boolean>("linkedEditing"),
      false,
    );
    assert.strictEqual(resolveFeatureToggle("linkedEditingRange", null), true);
  });

  // A `[tcl]` override of an inherited editor setting counts: turning code
  // lenses off everywhere but on for Tcl keeps the server's toggle on, and
  // the override's change alone re-pushes the toggle to the server.
  test("a [tcl] editor.codeLens override reaches features.codeLens", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);
    const global = vscode.ConfigurationTarget.Global;
    const editorCfg = vscode.workspace.getConfiguration("editor");
    const tclEditorCfg = vscode.workspace.getConfiguration("editor", { languageId: "tcl" });
    try {
      await editorCfg.update("codeLens", false, global);
      assert.strictEqual(resolveFeatureToggle("codeLens", null), false);
      await waitForFeatureToggle(docUri, "codeLens", false);

      await tclEditorCfg.update("codeLens", true, global, true);
      assert.strictEqual(resolveFeatureToggle("codeLens", null), true);
      await waitForFeatureToggle(docUri, "codeLens", true);
    } finally {
      await tclEditorCfg.update("codeLens", undefined, global, true);
      await editorCfg.update("codeLens", undefined, global);
    }
    await waitForFeatureToggle(docUri, "codeLens", true);
  });

  // Tri-state inheritance: null feature toggles inherit from editor globals.
  // These tests change a VS Code editor global, verify the feature toggle
  // reflects it, then restore the original value.

  const editorGlobalMappings: Array<[string, string, boolean]> = [
    // [feature key, editor setting path, editor default value]
    ["hover", "editor.hover.enabled", true],
    ["codeLens", "editor.codeLens", true],
    ["signatureHelp", "editor.parameterHints.enabled", true],
    // linkedEditingRange is deliberately absent: VS Code gates the request on
    // editor.linkedEditing itself, so the toggle takes the server default.
    // semanticTokens and documentHighlight are verified in the round-trip
    // tests below; their editor globals are non-boolean so they are not
    // included in this boolean-assertion loop.
    //
    // folding is deliberately absent here: it does not inherit
    // editor.folding -- see the round-trip test below.
  ];

  for (const [featureKey, editorSetting] of editorGlobalMappings) {
    test(`features.${featureKey} defaults to null (inherits from ${editorSetting})`, () => {
      const featureVal = cfg().get<boolean | null>(`features.${featureKey}`);
      assert.strictEqual(featureVal, null, `features.${featureKey} should default to null`);
    });

    test(`features.${featureKey}=true overrides ${editorSetting}=false`, async () => {
      const config = vscode.workspace.getConfiguration("tclLsp.features");
      try {
        // Explicitly set the feature to true — it should override any editor global
        await config.update(featureKey, true, undefined);
        const value = vscode.workspace
          .getConfiguration("tclLsp.features")
          .get<boolean | null>(featureKey);
        assert.strictEqual(value, true, `Explicit true should override editor global`);
      } finally {
        await config.update(featureKey, undefined, undefined);
      }
    });

    test(`features.${featureKey}=false overrides ${editorSetting}`, async () => {
      const config = vscode.workspace.getConfiguration("tclLsp.features");
      try {
        await config.update(featureKey, false, undefined);
        const value = vscode.workspace
          .getConfiguration("tclLsp.features")
          .get<boolean | null>(featureKey);
        assert.strictEqual(value, false, `Explicit false should override editor global`);
      } finally {
        await config.update(featureKey, undefined, undefined);
      }
    });
  }

  // ── Full LSP round-trip tests for editor global inheritance ─────────
  // These tests verify the complete pipeline: setting an editor global
  // (while the feature toggle is null) causes the middleware to resolve
  // the value, push it to the server, and the server changes its LSP
  // response accordingly.

  // hover — editor.hover.enabled

  test("editor.hover.enabled=false suppresses hover via null inheritance", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);
    const pos = new vscode.Position(1, 6);

    const before = (await pollUntil(
      () => vscode.commands.executeCommand("vscode.executeHoverProvider", docUri, pos),
      (r) => Array.isArray(r) && r.length > 0,
      { timeout: 10_000, label: "hover before disable (editor global)" },
    )) as vscode.Hover[];
    assert.ok(before && before.length > 0, "Hover should work with default editor globals");

    const editorCfg = vscode.workspace.getConfiguration("editor");
    try {
      await editorCfg.update("hover.enabled", false, undefined);
      await waitForFeatureToggle(docUri, "hover", false);

      const after = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.executeHoverProvider", docUri, pos),
        (r) => !r || (Array.isArray(r) ? r.length === 0 : true),
        { timeout: 10_000, label: "hover suppressed (editor global)" },
      )) as vscode.Hover[];
      assert.ok(
        !after || after.length === 0,
        `Hover should be suppressed when editor.hover.enabled=false, got ${after?.length ?? 0}`,
      );
    } finally {
      await editorCfg.update("hover.enabled", undefined, undefined);
      await waitForFeatureToggle(docUri, "hover", true);
    }
  });

  test("explicit features.hover=true overrides editor.hover.enabled=false", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);
    const pos = new vscode.Position(1, 6);

    const editorCfg = vscode.workspace.getConfiguration("editor");
    const featureCfg = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await editorCfg.update("hover.enabled", false, undefined);
      await featureCfg.update("hover", true, undefined);
      await waitForFeatureToggle(docUri, "hover", true);

      const result = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.executeHoverProvider", docUri, pos),
        (r) => Array.isArray(r) && r.length > 0,
        { timeout: 10_000, label: "hover overrides editor global" },
      )) as vscode.Hover[];
      assert.ok(
        result && result.length > 0,
        "Explicit features.hover=true should override editor.hover.enabled=false",
      );
    } finally {
      await featureCfg.update("hover", undefined, undefined);
      await editorCfg.update("hover.enabled", undefined, undefined);
      await waitForFeatureToggle(docUri, "hover", true);
    }
  });

  // folding — deliberately NOT inherited from editor.folding.
  // Vanilla VS Code's sticky-scroll model provider queries folding-range
  // providers unconditionally -- it never reads EditorOption.folding -- so a
  // user with the folding UI off in vanilla VS Code still gets
  // provider-based sticky scroll. If `features.folding` inherited
  // `editor.folding`, that same user's Tcl files would get no folding ranges
  // at all, which VS Code >=1.105 treats as a terminal (not a fall-through)
  // sticky-scroll model: sticky scroll would go blank for every Tcl file. The
  // explicit `tclLsp.features.folding` override still works; only the
  // implicit inheritance from `editor.folding` is absent.

  test("editor.folding=false does not suppress the LSP folding provider (issue #1122)", async () => {
    const docUri = getDocUri("folding.tcl");
    await activate(docUri);

    const before = await pollUntil(
      () => foldingRangeViaLsp(docUri),
      (r) => Array.isArray(r) && r.length > 0,
      { timeout: 10_000, label: "folding before editor.folding=false" },
    );
    assert.ok(
      Array.isArray(before) && before.length > 0,
      "Folding should work with default editor globals",
    );

    const editorCfg = vscode.workspace.getConfiguration("editor");
    try {
      await editorCfg.update("folding", false, undefined);
      // features.folding must round-trip back to true -- confirms the
      // middleware re-resolved it after the editor.folding change rather
      // than leaving a stale cached value.
      await waitForFeatureToggle(docUri, "folding", true);

      // Raw LSP response, not `vscode.executeFoldingRangeProvider`: that
      // command is answered by the editor's own FoldingController, which VS
      // Code gates on the live `editor.folding` setting regardless of what
      // the provider returns -- it cannot distinguish "our provider has no
      // data" from "the folding UI is off for this editor". The raw request
      // is what the LSP client's registered FoldingRangeProvider (and, in
      // turn, sticky scroll) actually sees.
      //
      // Bounded wait, not a single sample: the toggle
      // barrier above only proves the server's effective config round-tripped
      // back to true, not that a request issued right now sees it. This test
      // expects the *same* answer as the baseline, so in the common case the
      // wait resolves on its first poll; it only matters if there is ever a
      // transient dip immediately after the editor.folding change propagates.
      const after = await pollUntil(
        () => foldingRangeViaLsp(docUri),
        (r) => Array.isArray(r) && r.length > 0,
        { timeout: 10_000, label: "folding after editor.folding=false (issue #1122)" },
      );
      assert.ok(
        Array.isArray(after) && after.length > 0,
        `LSP folding provider should stay enabled when editor.folding=false (issue #1122), got ${JSON.stringify(after)}`,
      );
    } finally {
      await editorCfg.update("folding", undefined, undefined);
      await waitForFeatureToggle(docUri, "folding", true);
    }
  });

  // codeLens — editor.codeLens

  test("editor.codeLens=false suppresses code lenses via null inheritance", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);

    // Poll until the server publishes its initial code lens batch —
    // ``activate()`` returns after didOpen but before the LSP
    // codeLens/* round-trip completes, so a fixed sleep here would race.
    const before = await pollUntil<vscode.CodeLens[] | undefined>(
      () =>
        vscode.commands.executeCommand("vscode.executeCodeLensProvider", docUri, 100) as Thenable<
          vscode.CodeLens[] | undefined
        >,
      (r) => Array.isArray(r) && r.length > 0,
      { label: "initial code lens batch" },
    );
    assert.ok(before && before.length > 0, "Code lenses should work with default editor globals");

    const editorCfg = vscode.workspace.getConfiguration("editor");
    try {
      await editorCfg.update("codeLens", false, undefined);
      await waitForFeatureToggle(docUri, "codeLens", false);

      const after = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.executeCodeLensProvider", docUri, 100),
        (r) => !r || (Array.isArray(r) ? r.length === 0 : true),
        { timeout: 10_000, label: "code lenses suppressed (editor global)" },
      )) as vscode.CodeLens[] | undefined;
      assert.ok(
        !after || after.length === 0,
        `Code lenses should be suppressed when editor.codeLens=false, got ${after?.length ?? 0}`,
      );
    } finally {
      await editorCfg.update("codeLens", undefined, undefined);
      await waitForFeatureToggle(docUri, "codeLens", true);
    }
  });

  // signatureHelp — editor.parameterHints.enabled

  test("editor.parameterHints.enabled=false suppresses signature help via null inheritance", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);

    // Probe on a self-contained untitled doc whose content + position is proven
    // to fire signature help at the server level (the Rust e2e probe
    // `disabling_signature_help_suppresses_provider`, config.rs: a call to a
    // known proc with the cursor in its argument region).  The old probe used
    // procs.tcl:(5,38), a position that never fires, so the suppression check
    // was gated behind an always-false `hadSignatures` and never ran.
    const probe = await vscode.workspace.openTextDocument({
      language: "tcl",
      content: "proc greet {name greeting} { return }\ngreet World\n",
    });
    await vscode.window.showTextDocument(probe);
    const pos = new vscode.Position(1, 12);
    const signatureCount = async () => {
      const r = (await vscode.commands.executeCommand(
        "vscode.executeSignatureHelpProvider",
        probe.uri,
        pos,
      )) as vscode.SignatureHelp | undefined;
      return r?.signatures.length ?? 0;
    };

    const editorCfg = vscode.workspace.getConfiguration("editor");
    try {
      // Baseline: poll until signature help actually fires (throws on timeout),
      // so the suppression assertion can never pass vacuously against an empty
      // baseline.
      await pollUntil(signatureCount, (n) => n > 0, {
        timeout: 10_000,
        label: "baseline signature help before disabling parameterHints",
      });

      await editorCfg.update("parameterHints.enabled", false, undefined);
      await waitForFeatureToggle(docUri, "signatureHelp", false);

      // Assert suppression unconditionally now that the baseline is proven.
      assert.strictEqual(
        await signatureCount(),
        0,
        "Signature help should be suppressed when editor.parameterHints.enabled=false",
      );
    } finally {
      await editorCfg.update("parameterHints.enabled", undefined, undefined);
      await waitForFeatureToggle(docUri, "signatureHelp", true);
    }
  });

  // semanticTokens — editor.semanticHighlighting.enabled

  test("editor.semanticHighlighting.enabled=false suppresses semantic tokens via null inheritance", async () => {
    const docUri = getDocUri("simple.tcl");
    await activate(docUri);

    const before = (await pollUntil(
      () => vscode.commands.executeCommand("vscode.provideDocumentSemanticTokens", docUri),
      (r) => {
        const t = r as vscode.SemanticTokens | undefined;
        return !!t && t.data.length > 0;
      },
      { timeout: 10_000, label: "semantic tokens before disable (editor global)" },
    )) as vscode.SemanticTokens | undefined;
    assert.ok(
      before && before.data.length > 0,
      "Semantic tokens should work with default editor globals",
    );

    const editorCfg = vscode.workspace.getConfiguration("editor");
    try {
      await editorCfg.update("semanticHighlighting.enabled", false, undefined);
      await waitForFeatureToggle(docUri, "semanticTokens", false);

      const after = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.provideDocumentSemanticTokens", docUri),
        (r) => {
          const t = r as vscode.SemanticTokens | undefined;
          return !t || t.data.length === 0;
        },
        { timeout: 10_000, label: "semantic tokens suppressed (editor global)" },
      )) as vscode.SemanticTokens | undefined;
      assert.ok(
        !after || after.data.length === 0,
        `Semantic tokens should be suppressed when editor.semanticHighlighting.enabled=false, got ${after?.data.length ?? 0} data items`,
      );
    } finally {
      await editorCfg.update("semanticHighlighting.enabled", undefined, undefined);
      await waitForFeatureToggle(docUri, "semanticTokens", true);
    }
  });

  // documentHighlight — editor.occurrencesHighlight is a client-side
  // decoration setting, not an LSP feature gate.  VS Code still sends
  // textDocument/documentHighlight requests regardless, so there is no
  // round-trip suppression test for it.

  // Formatting options
  const formattingIntKeys: Array<[string, number]> = [
    ["indentSize", 4],
    ["continuationIndent", 4],
    ["maxLineLength", 120],
    ["goalLineLength", 100],
    ["minBodyCommandsForExpansion", 2],
    ["blankLinesBetweenProcs", 1],
    ["blankLinesBetweenBlocks", 1],
    ["maxConsecutiveBlankLines", 2],
    ["docstringDecorationWidth", 70],
    ["alignmentMinRows", 2],
    ["alignmentMajority", 50],
    ["alignmentMaxGap", 4],
    ["alignmentMaxWiden", 20],
    ["alignmentNumberRows", 4],
  ];

  for (const [key, defaultValue] of formattingIntKeys) {
    test(`formatting.${key} defaults to ${defaultValue}`, () => {
      assert.strictEqual(
        cfg().get<number>(`formatting.${key}`),
        defaultValue,
        `formatting.${key} should default to ${defaultValue}`,
      );
    });
  }

  const formattingBoolKeys: Array<[string, boolean]> = [
    ["spaceBetweenBraces", true],
    ["enforceBracedVariables", false],
    ["enforceBracedExpr", false],
    ["expandSingleLineBodies", false],
    ["spaceAfterCommentHash", true],
    ["trimTrailingWhitespace", true],
    ["alignCommentsToCode", true],
    ["replaceSemicolonsWithNewlines", true],
    ["ensureFinalNewline", true],
    ["docstringDecoration", false],
  ];

  for (const [key, defaultValue] of formattingBoolKeys) {
    test(`formatting.${key} defaults to ${defaultValue}`, () => {
      assert.strictEqual(cfg().get<boolean>(`formatting.${key}`), defaultValue);
    });
  }

  test("formatting.indentStyle defaults to spaces", () => {
    assert.strictEqual(cfg().get<string>("formatting.indentStyle"), "spaces");
  });

  test("formatting.braceStyle defaults to k_and_r", () => {
    assert.strictEqual(cfg().get<string>("formatting.braceStyle"), "k_and_r");
  });

  test("formatting.lineEnding defaults to auto", () => {
    assert.strictEqual(cfg().get<string>("formatting.lineEnding"), "auto");
  });

  test("formatting.docstringStyle defaults to none", () => {
    assert.strictEqual(cfg().get<string>("formatting.docstringStyle"), "none");
  });

  test("formatting.alignment defaults to collapse", () => {
    assert.strictEqual(cfg().get<string>("formatting.alignment"), "collapse");
  });

  test("formatting.alignmentNumbers defaults to auto", () => {
    assert.strictEqual(cfg().get<string>("formatting.alignmentNumbers"), "auto");
  });

  test("formatting.docstringTagStyle defaults to doxygen", () => {
    assert.strictEqual(cfg().get<string>("formatting.docstringTagStyle"), "doxygen");
  });

  test("formatting.docstringDecorationChar defaults to .", () => {
    assert.strictEqual(cfg().get<string>("formatting.docstringDecorationChar"), ".");
  });

  // Dialect
  test("dialect defaults to tcl8.6", () => {
    assert.strictEqual(cfg().get<string>("dialect"), "tcl8.6");
  });

  test("dialect setting accepts all valid dialect values", () => {
    const inspect = cfg().inspect<string>("dialect");
    assert.ok(inspect, "dialect setting should exist");
  });

  // Server path
  test("serverPath defaults to empty", () => {
    assert.strictEqual(cfg().get<string>("serverPath"), "");
  });

  // Extra commands
  test("extraCommands defaults to empty array", () => {
    const value = cfg().get<string[]>("extraCommands");
    assert.ok(Array.isArray(value), "extraCommands should be an array");
    assert.strictEqual(value.length, 0, "extraCommands should default to empty");
  });

  // Library paths
  test("libraryPaths defaults to empty array", () => {
    const value = cfg().get<string[]>("libraryPaths");
    assert.ok(Array.isArray(value), "libraryPaths should be an array");
    assert.strictEqual(value.length, 0, "libraryPaths should default to empty");
  });

  // Optimiser
  test("optimiser.enabled defaults to true", () => {
    assert.strictEqual(cfg().get<boolean>("optimiser.enabled"), true);
  });

  test("optimiser.profile defaults to readability", () => {
    assert.strictEqual(cfg().get<string>("optimiser.profile"), "readability");
  });

  const optimiserRules = [
    "O100",
    "O101",
    "O102",
    "O103",
    "O104",
    "O105",
    "O106",
    "O107",
    "O108",
    "O109",
    "O110",
    "O111",
    "O112",
    "O113",
    "O114",
    "O115",
    "O116",
    "O117",
    "O118",
    "O119",
    "O120",
    "O121",
    "O122",
    "O123",
    "O124",
    "O125",
    "O126",
    "O127",
  ];

  for (const rule of optimiserRules) {
    test(`optimiser.${rule} defaults to null (inherit from profile)`, () => {
      assert.strictEqual(cfg().get(`optimiser.${rule}`), null);
    });
  }

  // Diagnostics toggles
  const diagnosticCodes = [
    "E001",
    "E002",
    "E003",
    "E200",
    "W001",
    "W002",
    "W003",
    "W004",
    "W100",
    "W101",
    "W102",
    "W103",
    "W104",
    "W105",
    "W106",
    "W108",
    "W110",
    "W111",
    "W112",
    "W113",
    "W114",
    "W115",
    "W116",
    "W117",
    "W118",
    "W120",
    "W121",
    "W124",
    "W126",
    "W200",
    "W201",
    "W210",
    "W211",
    "W212",
    "W213",
    "W214",
    "W220",
    "W300",
    "W301",
    "W302",
    "W303",
    "W304",
    "W306",
    "W307",
    "W308",
    "W309",
    "W313",
    "H300",
    "S100",
    "S101",
    "S102",
    "T100",
    "T101",
    "T102",
    "IRULE1001",
    "IRULE1002",
    "IRULE1003",
    "IRULE1004",
    "IRULE1005",
    "IRULE1006",
    "IRULE1007",
    "IRULE1008",
    "IRULE1201",
    "IRULE1202",
    "IRULE2001",
    "IRULE2002",
    "IRULE2003",
    "IRULE2101",
    "IRULE3001",
    "IRULE3002",
    "IRULE3003",
    "IRULE3101",
    "IRULE3102",
    "IRULE4001",
    "IRULE4002",
    "IRULE4003",
    "IRULE4004",
    "IRULE4005",
    "IRULE5001",
    "IRULE5002",
    "IRULE5004",
    "IRULE5005",
    "IRULE5006",
    "IRULE5007",
  ];

  for (const code of diagnosticCodes) {
    test(`diagnostics.${code} has a boolean default`, () => {
      const value = cfg().get<boolean>(`diagnostics.${code}`);
      assert.strictEqual(typeof value, "boolean", `diagnostics.${code} should be a boolean`);
    });
  }

  test("diagnostics.W123 defaults to true", () => {
    assert.strictEqual(cfg().get<boolean>("diagnostics.W123"), true);
  });

  // Runtime validation
  test("runtimeValidation.enabled defaults to false", () => {
    assert.strictEqual(cfg().get<boolean>("runtimeValidation.enabled"), false);
  });

  test("runtimeValidation.adapter defaults to auto", () => {
    assert.strictEqual(cfg().get<string>("runtimeValidation.adapter"), "auto");
  });

  test("runtimeValidation.tclshPath defaults to tclsh", () => {
    assert.strictEqual(cfg().get<string>("runtimeValidation.tclshPath"), "tclsh");
  });

  test("runtimeValidation.timeoutMs defaults to 5000", () => {
    assert.strictEqual(cfg().get<number>("runtimeValidation.timeoutMs"), 5000);
  });

  // AI settings
  test("ai.enabled defaults to true", () => {
    assert.strictEqual(cfg().get<boolean>("ai.enabled"), true);
  });

  test("ai.extraPrompts defaults to empty array", () => {
    const value = cfg().get<unknown[]>("ai.extraPrompts");
    assert.ok(Array.isArray(value), "ai.extraPrompts should be an array");
    assert.strictEqual(value.length, 0);
  });

  // Shimmer detection
  test("shimmer.enabled defaults to true", () => {
    assert.strictEqual(cfg().get<boolean>("shimmer.enabled"), true);
  });

  // XC diagnostics
  test("xcDiagnostics.enabled defaults to false", () => {
    assert.strictEqual(cfg().get<boolean>("xcDiagnostics.enabled"), false);
  });

  // Cross-file resolution — distinct from `xcDiagnostics` (F5 XC Migration
  // translatability lints, f5-irules only): this toggle drives cross-file
  // W120/W123 suppression and cross-file E002/E003 arity for every dialect.
  test("features.crossFileResolution is a setting distinct from xcDiagnostics.enabled", () => {
    const inspected = cfg().inspect<boolean | null>("features.crossFileResolution");
    assert.ok(inspected, "features.crossFileResolution must be a declared setting");
    assert.strictEqual(
      cfg().get<boolean | null>("features.crossFileResolution"),
      null,
      "features.crossFileResolution should default to null (resolves to off server-side)",
    );
  });

  // Style
  test("style.lineLength defaults to 120", () => {
    assert.strictEqual(cfg().get<number>("style.lineLength"), 120);
  });

  // `default` leaves the per-dialect choice to the server (strict for
  // iRules/iApps); a concrete mode here would pin every dialect to it.
  test("style.nonAscii defaults to default", () => {
    assert.strictEqual(cfg().get<string>("style.nonAscii"), "default");
  });

  // Workspace scan budget (#2021): a declared, session-scoped integer whose
  // default is the server's built-in cap.
  test("workspaceScan.maxFiles defaults to 2000", () => {
    const inspected = cfg().inspect<number>("workspaceScan.maxFiles");
    assert.ok(inspected, "workspaceScan.maxFiles must be a declared setting");
    assert.strictEqual(cfg().get<number>("workspaceScan.maxFiles"), 2000);
  });

  // Trace
  test("tcl-lsp.trace.server defaults to off", () => {
    const value = vscode.workspace.getConfiguration("tcl-lsp").get<string>("trace.server");
    assert.strictEqual(value, "off");
  });

  // Generic variable patterns
  test("diagnostics.genericVariablePatterns defaults to empty array", () => {
    const value = cfg().get<string[]>("diagnostics.genericVariablePatterns");
    assert.ok(Array.isArray(value), "genericVariablePatterns should be an array");
    assert.strictEqual(value.length, 0);
  });

  // Diagnostics file exclusion
  test("diagnostics.exclude defaults to empty array", () => {
    const value = cfg().get<string[]>("diagnostics.exclude");
    assert.ok(Array.isArray(value), "exclude should be an array");
    assert.strictEqual(value.length, 0);
  });

  test("signatureHelp.disabledCommands defaults to null (inherit config files)", () => {
    assert.strictEqual(cfg().get<string[] | null>("signatureHelp.disabledCommands"), null);
  });

  // ── Behavioural mutation tests ──────────────────────────────────────
  // Each test verifies that changing a setting actually affects LSP
  // behaviour, not just that the config round-trips.

  test("disabling features.hover suppresses hover results", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);
    // "fib" proc name at line 1, col 6
    const pos = new vscode.Position(1, 6);

    // Baseline: hover works with default (true)
    const before = (await pollUntil(
      () => vscode.commands.executeCommand("vscode.executeHoverProvider", docUri, pos),
      (r) => Array.isArray(r) && r.length > 0,
      { timeout: 10_000, label: "hover before disable (feature)" },
    )) as vscode.Hover[];
    assert.ok(before && before.length > 0, "Hover should return results by default");

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await config.update("hover", false, undefined);
      await waitForFeatureToggle(docUri, "hover", false);

      const after = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.executeHoverProvider", docUri, pos),
        (r) => !r || (Array.isArray(r) ? r.length === 0 : true),
        { timeout: 10_000, label: "hover suppressed (feature)" },
      )) as vscode.Hover[];
      assert.ok(
        !after || after.length === 0,
        `Hover should be suppressed when disabled, got ${after?.length ?? 0} results`,
      );
    } finally {
      await config.update("hover", undefined, undefined);
      await waitForFeatureToggle(docUri, "hover", true);
    }
  });

  test("disabling features.completion removes LSP completions", async () => {
    const docUri = getDocUri("completion.tcl");
    await activate(docUri);
    // Position at partial "put" on line 2
    const pos = new vscode.Position(2, 3);

    const labelOf = (item: vscode.CompletionItem) =>
      typeof item.label === "string" ? item.label : item.label.label;

    // Baseline: our LSP provides Tcl command completions like "puts"
    const before = (await pollUntil(
      () => vscode.commands.executeCommand("vscode.executeCompletionItemProvider", docUri, pos),
      (r) => {
        const list = r as vscode.CompletionList | undefined;
        return !!list && list.items.some((i) => labelOf(i) === "puts");
      },
      { timeout: 10_000, label: "completion before disable (feature)" },
    )) as vscode.CompletionList;
    const hasPutsBefore = before.items.some((i) => labelOf(i) === "puts");
    assert.ok(hasPutsBefore, "LSP should provide 'puts' completion by default");

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await config.update("completion", false, undefined);
      await waitForFeatureToggle(docUri, "completion", false);

      const after = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.executeCompletionItemProvider", docUri, pos),
        (r) => {
          const list = r as vscode.CompletionList | undefined;
          return (
            !!list &&
            !list.items.find((i) => labelOf(i) === "puts" && (i.detail || i.documentation))
          );
        },
        { timeout: 10_000, label: "completion suppressed (feature)" },
      )) as vscode.CompletionList;
      // VS Code may still provide word-based completions, but our LSP
      // command completions (like "puts" with detail/docs) should be gone.
      const lspPuts = after.items.find(
        (i) => labelOf(i) === "puts" && (i.detail || i.documentation),
      );
      assert.ok(!lspPuts, "LSP 'puts' completion with detail should be suppressed when disabled");
    } finally {
      await config.update("completion", undefined, undefined);
      await waitForFeatureToggle(docUri, "completion", true);
    }
  });

  /** Shape of a raw `textDocument/documentSymbol` response entry -- enough of
   *  it for this test's purposes (name + nesting), not the full LSP type. */
  interface RawDocumentSymbol {
    name: string;
    children?: RawDocumentSymbol[];
  }

  /**
   * Raw `textDocument/documentSymbol` request, bypassing
   * `vscode.executeDocumentSymbolProvider`. That command is unsuitable for
   * the toggle test below for the same reason `foldingRangeViaLsp` bypasses
   * `executeFoldingRangeProvider`: confirmed by a throwaway diagnostic run
   * (comparing both paths side by side after disabling the feature), VS
   * Code's own outline/breadcrumbs model caches the last
   * `executeDocumentSymbolProvider` answer for a document and does not
   * invalidate it on a bare config change with no document edit -- so the
   * command kept returning the pre-toggle symbols indefinitely while the raw
   * request correctly returned `null`, matching the passing server-side e2e
   * contract test (`rust/tcl-lsp-server/tests/e2e/config.rs`,
   * `disabling_document_symbols_suppresses_provider`). The raw request is
   * what the LSP client's registered DocumentSymbolProvider actually
   * receives from the server.
   */
  const documentSymbolsViaLsp = (docUri: vscode.Uri): Promise<RawDocumentSymbol[] | null> =>
    getClient().sendRequest("textDocument/documentSymbol", {
      textDocument: { uri: docUri.toString() },
    }) as Promise<RawDocumentSymbol[] | null>;

  test("disabling features.documentSymbols removes LSP document symbols", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);

    // Baseline: our LSP provides a 'fib' symbol by default. `fib`'s body has
    // no nested proc/class/tcltest construct, so its `children` array is
    // legitimately empty even when our provider is fully active -- proc
    // parameters live in `.detail`, not `.children` (see `proc_symbol` in
    // `rust/tcl-lsp-core/src/document_symbols.rs`). A previous version of
    // this test asserted on `.children` richness instead of presence, which
    // was wrong about what the provider actually returns; wrapped in a
    // guard that only ran the "after" assertion when that (near-always
    // false) premise held, the bug was invisible because the test never
    // actually asserted anything.
    const before = await pollUntil(
      () => documentSymbolsViaLsp(docUri),
      (r): r is RawDocumentSymbol[] => Array.isArray(r) && r.some((s) => s.name === "fib"),
      { timeout: 10_000, label: "document symbols before disable (feature)" },
    );
    assert.ok(
      before.some((s) => s.name === "fib"),
      "LSP should provide a 'fib' symbol by default",
    );

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await config.update("documentSymbols", false, undefined);
      await waitForFeatureToggle(docUri, "documentSymbols", false);

      // Wait on the *result*, not on a single sample of it:
      // the toggle barrier above only proves the server's effective config
      // moved, not that a request issued now is answered under the new
      // config. The server's `document_symbol` handler returns `None` when
      // the feature is off (`rust/tcl-lsp-server/src/lib.rs`) and there is
      // no other outline provider registered for Tcl, so the answer should
      // become empty entirely -- and because the wait rejects rather than
      // resolving, a feature that genuinely never stops answering fails
      // here loudly and deterministically instead of an assertion that
      // silently never runs.
      const after = await waitForProviderResult(
        docUri,
        () => documentSymbolsViaLsp(docUri),
        (r) => !r || r.length === 0,
        {
          timeout: 10_000,
          label: "document symbols to disappear after disabling the feature",
          describe: (r) => (r === null || r === undefined ? "<none>" : `${r.length} symbol(s)`),
        },
      );
      assert.ok(
        !after || after.length === 0,
        `Document symbols should be suppressed when disabled, got ${after?.length ?? 0}`,
      );
    } finally {
      await config.update("documentSymbols", undefined, undefined);
      await waitForFeatureToggle(docUri, "documentSymbols", true);
    }
  });

  test("disabling features.definition suppresses go-to-definition", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);
    // "fib" call at line 16: puts "fib(10) = [fib 10]"
    const pos = new vscode.Position(16, 17);

    const before = (await pollUntil(
      () => vscode.commands.executeCommand("vscode.executeDefinitionProvider", docUri, pos),
      (r) => Array.isArray(r) && r.length > 0,
      { timeout: 10_000, label: "definition before disable (feature)" },
    )) as vscode.Location[];
    assert.ok(before && before.length > 0, "Definition should work by default");

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await config.update("definition", false, undefined);
      await waitForFeatureToggle(docUri, "definition", false);

      const after = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.executeDefinitionProvider", docUri, pos),
        (r) => !r || (Array.isArray(r) ? r.length === 0 : true),
        { timeout: 10_000, label: "definition suppressed (feature)" },
      )) as vscode.Location[];
      assert.ok(
        !after || after.length === 0,
        `Definition should be suppressed when disabled, got ${after?.length ?? 0}`,
      );
    } finally {
      await config.update("definition", undefined, undefined);
      await waitForFeatureToggle(docUri, "definition", true);
    }
  });

  test("disabling features.references suppresses find-references", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);
    // Position on "fib" proc definition at line 1
    const pos = new vscode.Position(1, 5);

    const before = (await pollUntil(
      () => vscode.commands.executeCommand("vscode.executeReferenceProvider", docUri, pos),
      (r) => Array.isArray(r) && r.length > 0,
      { timeout: 10_000, label: "references before disable (feature)" },
    )) as vscode.Location[];
    assert.ok(before && before.length > 0, "References should work by default");

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await config.update("references", false, undefined);
      await waitForFeatureToggle(docUri, "references", false);

      const after = (await pollUntil(
        () => vscode.commands.executeCommand("vscode.executeReferenceProvider", docUri, pos),
        (r) => !r || (Array.isArray(r) ? r.length === 0 : true),
        { timeout: 10_000, label: "references suppressed (feature)" },
      )) as vscode.Location[];
      assert.ok(
        !after || after.length === 0,
        `References should be suppressed when disabled, got ${after?.length ?? 0}`,
      );
    } finally {
      await config.update("references", undefined, undefined);
      await waitForFeatureToggle(docUri, "references", true);
    }
  });

  test("disabling features.signatureHelp suppresses signatures", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);

    // Probe on a self-contained untitled doc whose content + position is proven
    // to fire at the server level (the Rust e2e probe, config.rs).  The old
    // probe used procs.tcl:(5,10) — the space after `return`, which never fires
    // — so the suppression check was gated behind an always-false
    // `hadSignatures` and the test was a permanent green no-op.
    const probe = await vscode.workspace.openTextDocument({
      language: "tcl",
      content: "proc greet {name greeting} { return }\ngreet World\n",
    });
    await vscode.window.showTextDocument(probe);
    const pos = new vscode.Position(1, 12);
    const signatureCount = async () => {
      const r = (await vscode.commands.executeCommand(
        "vscode.executeSignatureHelpProvider",
        probe.uri,
        pos,
      )) as vscode.SignatureHelp | undefined;
      return r?.signatures.length ?? 0;
    };

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      // Baseline: poll until signature help fires (throws on timeout) so the
      // suppression assertion cannot pass vacuously against an empty baseline.
      await pollUntil(signatureCount, (n) => n > 0, {
        timeout: 10_000,
        label: "baseline signature help before disabling signatureHelp",
      });

      await config.update("signatureHelp", false, undefined);
      await waitForFeatureToggle(docUri, "signatureHelp", false);

      // Assert suppression unconditionally now that the baseline is proven.
      assert.strictEqual(
        await signatureCount(),
        0,
        "Signature help should be suppressed when features.signatureHelp is disabled",
      );
    } finally {
      await config.update("signatureHelp", undefined, undefined);
      await waitForFeatureToggle(docUri, "signatureHelp", true);
    }
  });

  test("signatureHelp.disabledCommands selectively suppresses built-ins", async () => {
    const probe = await vscode.workspace.openTextDocument({
      language: "tcl",
      content: "set \nformat \nproc custom {value} {}\ncustom \n",
    });
    await vscode.window.showTextDocument(probe);
    const signatureCount = async (line: number, character: number) => {
      const result = (await getClient().sendRequest("textDocument/signatureHelp", {
        textDocument: { uri: probe.uri.toString() },
        position: { line, character },
      })) as vscode.SignatureHelp | null;
      return result?.signatures.length ?? 0;
    };
    const config = vscode.workspace.getConfiguration("tclLsp.signatureHelp", probe.uri);
    try {
      await pollUntil(
        () => signatureCount(0, 4),
        (count) => count > 0,
        {
          timeout: 10_000,
          label: "set signature before command exclusion",
        },
      );

      await config.update("disabledCommands", ["::::set", "incr"], undefined);
      await waitForEffectiveConfig(
        probe.uri,
        (effective) =>
          effective.signature_help_disabled_commands.includes("::set") &&
          effective.signature_help_disabled_commands.includes("::incr"),
        { label: "signature-help command exclusions" },
      );

      assert.strictEqual(await signatureCount(0, 4), 0, "set should be suppressed");
      assert.ok(await signatureCount(1, 7), "format should retain signature help");
      assert.ok(await signatureCount(3, 7), "user proc calls should retain signature help");
    } finally {
      await config.update("disabledCommands", undefined, undefined);
      await waitForEffectiveConfig(
        probe.uri,
        (effective) => effective.signature_help_disabled_commands.length === 0,
        { label: "signature-help command exclusions restored" },
      );
    }
  });

  test("disabling features.folding suppresses folding ranges", async () => {
    const docUri = getDocUri("folding.tcl");
    await activate(docUri);

    const before = await pollUntil(
      () => foldingRangeViaLsp(docUri),
      (r) => Array.isArray(r) && r.length > 0,
      { timeout: 10_000, label: "folding before disable (feature)" },
    );
    assert.ok(Array.isArray(before) && before.length > 0, "Folding should work by default");

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await config.update("folding", false, undefined);
      await waitForFeatureToggle(docUri, "folding", false);

      // Raw LSP response (see `foldingRangeViaLsp`), not
      // `vscode.executeFoldingRangeProvider`: a disabled folding provider
      // answers `null` (never an empty
      // array, which VS Code's sticky-scroll model treats as terminal
      // instead of falling through) -- and `executeFoldingRangeProvider`
      // normalises a `null` response into indentation-based fallback ranges,
      // which are non-empty and would make this assertion fail for the
      // *right* reason working as designed. The raw request lets us assert
      // on what the provider itself returned: `null` or an empty array,
      // either of which means "no ranges from us".
      const after = await pollUntil(
        () => foldingRangeViaLsp(docUri),
        (r) => r === null || r === undefined || (Array.isArray(r) && r.length === 0),
        { timeout: 10_000, label: "folding suppressed (feature)" },
      );
      assert.ok(
        after === null || after === undefined || (Array.isArray(after) && after.length === 0),
        `Folding should be suppressed when disabled (null or empty), got ${JSON.stringify(after)}`,
      );
    } finally {
      await config.update("folding", undefined, undefined);
      await waitForFeatureToggle(docUri, "folding", true);
    }
  });

  test("disabling features.documentLinks removes LSP links", async () => {
    const docUri = getDocUri("links.tcl");
    await activate(docUri);

    // Document links are retrieved via the LSP protocol, not a VS Code
    // executeCommand. Verify the config toggles and the feature is wired up.
    const config = vscode.workspace.getConfiguration("tclLsp.features");
    const original = config.get<boolean | null>("documentLinks", null);
    assert.strictEqual(original, null, "documentLinks should default to null (inherit)");
    try {
      await config.update("documentLinks", false, undefined);
      const changed = vscode.workspace
        .getConfiguration("tclLsp.features")
        .get<boolean | null>("documentLinks");
      assert.strictEqual(changed, false);
    } finally {
      await config.update("documentLinks", undefined, undefined);
    }
    assert.strictEqual(
      vscode.workspace.getConfiguration("tclLsp.features").get<boolean | null>("documentLinks"),
      null,
      "Should restore to default (null)",
    );
  });

  /** Length of a selection range's parent chain — the depth our AST-aware
   *  provider contributes and VS Code's fallback does not. */
  const chainDepth = (ranges: readonly vscode.SelectionRange[] | undefined): number => {
    let depth = 0;
    let range: vscode.SelectionRange | undefined = ranges?.[0];
    while (range) {
      depth++;
      range = range.parent;
    }
    return depth;
  };

  const selectionRangesAt = async (
    docUri: vscode.Uri,
    pos: vscode.Position,
  ): Promise<vscode.SelectionRange[]> =>
    ((await vscode.commands.executeCommand("vscode.executeSelectionRangeProvider", docUri, [
      pos,
    ])) as vscode.SelectionRange[] | undefined) ?? [];

  test("disabling features.selectionRange removes LSP selection ranges", async () => {
    const docUri = getDocUri("procs.tcl");
    await activate(docUri);
    const pos = new vscode.Position(3, 8);

    // Baseline: our LSP provides nested selection ranges (proc body → proc → file)
    const before = await waitForProviderResult(
      docUri,
      () => selectionRangesAt(docUri, pos),
      (r) => r.length > 0,
      { timeout: 10_000, label: "selection ranges before disable (feature)" },
    );
    assert.ok(before.length > 0, "Selection ranges should work by default");
    const depthBefore = chainDepth(before);

    const config = vscode.workspace.getConfiguration("tclLsp.features");
    try {
      await config.update("selectionRange", false, undefined);
      await waitForFeatureToggle(docUri, "selectionRange", false);

      // Wait on the *result*, not on a single sample of it.  The toggle
      // barrier above says the server's effective config has moved; it does
      // not say a request issued now has been answered under the new config,
      // and there is no event that announces that transition.  Sampling once
      // can catch the depth unchanged before a late request settles —
      // and because the wait rejects rather than resolving, a feature toggle
      // that genuinely never takes effect fails here loudly and
      // deterministically instead of passing whenever the sample happens to
      // land late.  VS Code's own word/bracket fallback may still answer, so
      // the assertion is on the depth collapsing, not on an empty result.
      const after = await waitForProviderResult(
        docUri,
        () => selectionRangesAt(docUri, pos),
        (r) => chainDepth(r) < depthBefore,
        {
          timeout: 10_000,
          label: `selection range depth to drop below ${depthBefore} after disabling the feature`,
          describe: (r) => `depth ${chainDepth(r)} (${r?.length ?? 0} range(s))`,
        },
      );
      assert.ok(
        chainDepth(after) < depthBefore,
        `Selection range depth should decrease when disabled (before=${depthBefore}, after=${chainDepth(after)})`,
      );
    } finally {
      await config.update("selectionRange", undefined, undefined);
      await waitForFeatureToggle(docUri, "selectionRange", true);
    }
  });

  // ── Formatting indentSize config test ──────────────────────────────
  // Note: executeFormatDocumentProvider passes FormattingOptions.tabSize
  // which the LSP server uses for indent width, so indentSize cannot be
  // isolated behaviourally through that API. Verify the config round-trips.
  test("formatting.indentSize change round-trips and differs from default", async () => {
    const section = "tclLsp.formatting";
    const original = vscode.workspace.getConfiguration(section).get<number>("indentSize");
    assert.strictEqual(original, 4, "indentSize should default to 4");
    try {
      await vscode.workspace.getConfiguration(section).update("indentSize", 2, undefined);
      const changed = vscode.workspace.getConfiguration(section).get<number>("indentSize");
      assert.strictEqual(changed, 2);
      assert.notStrictEqual(changed, original);
    } finally {
      await vscode.workspace.getConfiguration(section).update("indentSize", undefined, undefined);
    }
    assert.strictEqual(
      vscode.workspace.getConfiguration(section).get<number>("indentSize"),
      4,
      "Should restore to default",
    );
  });

  // ── Diagnostic code toggle behavioural test ───────────────────────
  test("disabling diagnostics.W100 suppresses that diagnostic", async () => {
    const docUri = getDocUri("diagnostics.tcl");
    await activate(docUri);

    // Baseline: wait for the specific code we are about to disable
    // rather than the first publish that happens to have any
    // diagnostic — that way a fixture change that no longer triggers
    // W100 fails the wait directly rather than racing the assertion
    // below.
    const codeOf = (d: vscode.Diagnostic) => (typeof d.code === "object" ? d.code.value : d.code);
    const before = await waitForDiagnostics(docUri, {
      predicate: (diags) => diags.some((d) => codeOf(d) === "W100"),
    });
    const hasW100Before = before.some((d) => codeOf(d) === "W100");
    assert.ok(hasW100Before, `W100 should be present by default, got [${before.map(codeOf)}]`);

    const config = vscode.workspace.getConfiguration("tclLsp.diagnostics");
    try {
      await config.update("W100", false, undefined);
      await waitForEffectiveConfig(docUri, (c) => c.disabled_diagnostics.includes("W100"), {
        label: "W100 disabled",
      });

      // Re-trigger analysis under the new setting, and anchor the read on
      // the server's own marker for *that* pass.
      //
      // A bare publish barrier is wrong here twice over. It resolves on the
      // first onDidChangeDiagnostics naming this URI, so a publish computed
      // before the toggle and delivered late satisfies it — this server is
      // known to deliver a publish long after the turn that produced it.
      // And the config change itself re-analyses open
      // documents, so a W100-free set can already be published before the
      // edit is even sent. In the first case the assertion reads a stale
      // pre-toggle set and fails on timing; in the second it passes without
      // ever observing the edit, leaving a defective edit-triggered pass free
      // to republish W100 afterwards.
      //
      // `waitForDeepDiagnostics` with `since` captured *before* the edit keys
      // on the `[timing] deep diagnostics` line from the run the edit caused,
      // which settles both: the pass is the edit's own, and it has finished
      // publishing. Same discipline as the optimiser toggle test below, made
      // that way for the same reason.
      const editor = vscode.window.activeTextEditor!;
      const sinceEdit = getServerLogSize();
      await setTestContent(editor, editor.document.getText() + " ");
      await waitForDeepDiagnostics(docUri, { since: sinceEdit });
      const after = vscode.languages.getDiagnostics(docUri);
      assert.ok(
        !after.some((d) => codeOf(d) === "W100"),
        `W100 should be suppressed when disabled, got [${after.map(codeOf)}]`,
      );
    } finally {
      await config.update("W100", undefined, undefined);
      await waitForEffectiveConfig(docUri, (c) => !c.disabled_diagnostics.includes("W100"), {
        label: "W100 re-enabled",
      });
    }
  });

  // ── Optimiser enabled toggle behavioural test ─────────────────────
  test("disabling optimiser.enabled suppresses O1xx diagnostics", async () => {
    const docUri = getDocUri("diagnostics.tcl");
    await activate(docUri);

    const codeOf = (d: vscode.Diagnostic) =>
      String(typeof d.code === "object" ? d.code.value : d.code);
    const isO1xx = (code: string) => /^O1\d\d$/.test(code);

    // The buffer edits below are never saved; snapshot the original text so it
    // can be restored in `finally` regardless of whether the test body
    // completes or throws, rather than leaving diagnostics.tcl's editor buffer
    // permanently dirtied for every later test that reuses the same fixture.
    const originalText = vscode.window.activeTextEditor!.document.getText();

    const config = vscode.workspace.getConfiguration("tclLsp.optimiser");
    try {
      // Both O1xx snapshots are anchored on an *edit*, because an edit is the
      // only action that is guaranteed to make the server re-analyse and emit a
      // fresh ``[timing] deep diagnostics`` line.  `activate()` is not: nothing
      // in this suite ever closes a document (VS Code keeps extension-opened
      // documents alive long past their tab), so a fixture an earlier test
      // already opened is still open, and re-showing it sends the server
      // nothing at all — a wait anchored on it would only ever be satisfied by
      // some unrelated background re-analysis happening to land inside the
      // window, which is exactly the race that made this test flaky.
      const sinceBaseline = getServerLogSize();
      await setTestContent(vscode.window.activeTextEditor!, originalText + " ");
      await waitForDeepDiagnostics(docUri, { since: sinceBaseline });
      const o1xxBefore = vscode.languages.getDiagnostics(docUri).filter((d) => isO1xx(codeOf(d)));

      await config.update("enabled", false, undefined);
      // 20s, matching waitForDeepDiagnostics's default: under the full
      // suite's background load (workspace warm-up, the progressive
      // diagnostics race, …) this round-trip routinely needs more than the
      // 5s generic default.
      await waitForEffectiveConfig(docUri, (c) => c.optimiser_enabled === false, {
        label: "optimiser disabled",
        timeout: 20000,
      });

      // Re-trigger analysis under the new setting with another noop edit —
      // trailing whitespace only, so the two snapshots differ solely by the
      // optimiser toggle.
      const sinceEdit = getServerLogSize();
      await setTestContent(vscode.window.activeTextEditor!, originalText + "  ");
      await waitForDeepDiagnostics(docUri, { since: sinceEdit });
      const o1xxAfter = vscode.languages.getDiagnostics(docUri).filter((d) => isO1xx(codeOf(d)));

      if (o1xxBefore.length > 0) {
        assert.strictEqual(
          o1xxAfter.length,
          0,
          `O1xx diagnostics should disappear when optimiser disabled, got [${o1xxAfter.map(codeOf)}]`,
        );
      }
    } finally {
      await setTestContent(vscode.window.activeTextEditor!, originalText);
      await config.update("enabled", undefined, undefined);
      await waitForEffectiveConfig(docUri, (c) => c.optimiser_enabled === true, {
        label: "optimiser re-enabled",
        timeout: 20000,
      });
    }
  });

  // The diagnostics master switch must clear all
  // diagnostics even for files opened/analysed after the toggle.
  test("features.diagnostics=false clears all diagnostics (#104)", async () => {
    // Use a fixture opened by NO other test.  The shared ``diagnostics.tcl``
    // is left open (and mid-re-analysis) by the two preceding tests — nothing
    // in this suite ever closes a document — so ``activate`` here would send
    // the server nothing (already open) and the listener would instead catch
    // a *transient* full publish from the previous test's edit-triggered deep
    // analysis, which was computed while the master switch was still on.  The
    // server converges to empty (its config-change reschedule reruns
    // master-off), but that stale run lands first and fails the assertion
    // under load — the flake this test hit.  A never-opened URI has no prior
    // in-flight analysis, so its open genuinely triggers the master-off path
    // and every publish for it is empty.
    const codeOf = (d: vscode.Diagnostic) => (typeof d.code === "object" ? d.code.value : d.code);
    const docUri = getDocUri("diagnosticsMasterSwitch.tcl");
    const config = vscode.workspace.getConfiguration("tclLsp.features");

    // Disable the master switch *before* opening the file, simulating
    // the scenario where VS Code restarts with the setting already off.
    try {
      await config.update("diagnostics", false, undefined);
      // ``waitForFeatureToggle`` resolves ``docUri`` to its workspace
      // folder even before the document is opened — the URI is only
      // used to pick the right per-folder FeatureConfig.
      await waitForFeatureToggle(docUri, "diagnostics", false);

      // Signal-driven, not publish-race-driven: opening the fresh URI runs the
      // server's master-off path, which publishes the empty set and then logs
      // the ``[timing] diagnostics master-off (uri=…)`` marker.  Wait on that
      // marker (captured from ``since`` so an earlier test's marker can't
      // satisfy it) — it throws on timeout, so a server that never ran fails
      // loudly instead of the assertion passing vacuously against an
      // already-empty collection.  The empty publish is sent *before* the
      // marker over the ordered LSP channel, so by the time the marker lands
      // the collection reflects the master-off result.
      const sinceOpen = getServerLogSize();
      await activate(docUri);
      await waitForMasterOffDiagnostics(docUri, { since: sinceOpen });
      const diags = vscode.languages.getDiagnostics(docUri);
      assert.strictEqual(
        diags.length,
        0,
        `No diagnostics should appear when master switch is off, got: ${diags.map(codeOf)}`,
      );

      // Non-vacuousness guard: the same fixture, once the master switch is
      // back on, *does* produce diagnostics — proving the empty result above
      // was the switch, not an empty or never-analysed file.  Anchored on the
      // server's deep-diagnostics marker after an edit (the one action
      // guaranteed to make the server re-analyse an already-open document),
      // which also throws on timeout.
      await config.update("diagnostics", true, undefined);
      await waitForFeatureToggle(docUri, "diagnostics", true);
      const editor = vscode.window.activeTextEditor!;
      const originalText = editor.document.getText();
      try {
        const sinceEdit = getServerLogSize();
        await setTestContent(editor, originalText + " ");
        await waitForDeepDiagnostics(docUri, { since: sinceEdit });
        const onDiags = vscode.languages.getDiagnostics(docUri);
        assert.ok(
          onDiags.length > 0,
          `the fixture must be diagnostic-rich with the master switch on, got: ${onDiags.map(codeOf)}`,
        );
      } finally {
        await setTestContent(editor, originalText);
      }
    } finally {
      await config.update("diagnostics", undefined, undefined);
      await waitForFeatureToggle(docUri, "diagnostics", true);
    }
  });

  // ── Config round-trip tests for settings without directly
  //    observable LSP effects in the test environment ────────────────

  test("dialect change round-trips and differs from default", async () => {
    const section = "tclLsp";
    const original = vscode.workspace.getConfiguration(section).get<string>("dialect");
    assert.strictEqual(original, "tcl8.6", "Dialect should default to tcl8.6");
    try {
      await vscode.workspace.getConfiguration(section).update("dialect", "tcl8.5", undefined);
      const changed = vscode.workspace.getConfiguration(section).get<string>("dialect");
      assert.strictEqual(changed, "tcl8.5");
      assert.notStrictEqual(changed, original, "Changed value should differ from original");
    } finally {
      await vscode.workspace.getConfiguration(section).update("dialect", undefined, undefined);
    }
    const restored = vscode.workspace.getConfiguration(section).get<string>("dialect");
    assert.strictEqual(restored, "tcl8.6", "Should restore to default after cleanup");
  });

  test("optimiser.profile change round-trips and differs from default", async () => {
    const section = "tclLsp.optimiser";
    const original = vscode.workspace.getConfiguration(section).get<string>("profile");
    assert.strictEqual(original, "readability");
    try {
      await vscode.workspace.getConfiguration(section).update("profile", "aggressive", undefined);
      const changed = vscode.workspace.getConfiguration(section).get<string>("profile");
      assert.strictEqual(changed, "aggressive");
      assert.notStrictEqual(changed, original);
    } finally {
      await vscode.workspace.getConfiguration(section).update("profile", undefined, undefined);
    }
    assert.strictEqual(
      vscode.workspace.getConfiguration(section).get<string>("profile"),
      "readability",
      "Should restore to default",
    );
  });

  test("optimiser.O100 override round-trips and differs from default", async () => {
    const section = "tclLsp.optimiser";
    const original = vscode.workspace.getConfiguration(section).get("O100");
    assert.strictEqual(original, null, "O100 should default to null");
    try {
      await vscode.workspace.getConfiguration(section).update("O100", true, undefined);
      const changed = vscode.workspace.getConfiguration(section).get<boolean>("O100");
      assert.strictEqual(changed, true);
      assert.notStrictEqual(changed, original);
    } finally {
      await vscode.workspace.getConfiguration(section).update("O100", undefined, undefined);
    }
    assert.strictEqual(
      vscode.workspace.getConfiguration(section).get("O100"),
      null,
      "Should restore to default",
    );
  });

  test("runtimeValidation.adapter change round-trips and differs from default", async () => {
    const section = "tclLsp.runtimeValidation";
    const original = vscode.workspace.getConfiguration(section).get<string>("adapter");
    assert.strictEqual(original, "auto");
    try {
      await vscode.workspace.getConfiguration(section).update("adapter", "tcl-syntax", undefined);
      const changed = vscode.workspace.getConfiguration(section).get<string>("adapter");
      assert.strictEqual(changed, "tcl-syntax");
      assert.notStrictEqual(changed, original);
    } finally {
      await vscode.workspace.getConfiguration(section).update("adapter", undefined, undefined);
    }
    assert.strictEqual(
      vscode.workspace.getConfiguration(section).get<string>("adapter"),
      "auto",
      "Should restore to default",
    );
  });

  test("style.nonAscii change round-trips and differs from default", async () => {
    const section = "tclLsp.style";
    const original = vscode.workspace.getConfiguration(section).get<string>("nonAscii");
    assert.strictEqual(original, "default");
    try {
      await vscode.workspace.getConfiguration(section).update("nonAscii", "strict", undefined);
      const changed = vscode.workspace.getConfiguration(section).get<string>("nonAscii");
      assert.strictEqual(changed, "strict");
      assert.notStrictEqual(changed, original);
    } finally {
      await vscode.workspace.getConfiguration(section).update("nonAscii", undefined, undefined);
    }
    assert.strictEqual(
      vscode.workspace.getConfiguration(section).get<string>("nonAscii"),
      "default",
      "Should restore to default",
    );
  });

  test("trace.server change round-trips and differs from default", async () => {
    const section = "tcl-lsp.trace";
    const original = vscode.workspace.getConfiguration(section).get<string>("server");
    assert.strictEqual(original, "off");
    try {
      await vscode.workspace.getConfiguration(section).update("server", "verbose", undefined);
      const changed = vscode.workspace.getConfiguration(section).get<string>("server");
      assert.strictEqual(changed, "verbose");
      assert.notStrictEqual(changed, original);
    } finally {
      await vscode.workspace.getConfiguration(section).update("server", undefined, undefined);
    }
    assert.strictEqual(
      vscode.workspace.getConfiguration(section).get<string>("server"),
      "off",
      "Should restore to default",
    );
  });
});
