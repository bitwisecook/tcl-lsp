# tcl-lsp issue report

- **File:** `main.tcl` at 7:7
- **tcl-lsp:** `2.2.7-711+ged81f841` (`debug` build)
- **Dialect:** `tcl8.6`, chosen by **default**: no tier named a dialect; the server's default environment
- **Load tree:** 1 file (1 workspace), 5 unresolved
- **Diagnostics:** 0
- **Generated:** 2026-12-18T00:03:21Z

> The report contains the source of the named file and of every workspace file its load tree reads, but no other workspace file. Library files are listed by path, version and hash unless you ask for their text. Paths are made relative to the workspace (your home directory becomes ~), and no environment variables or credentials are included. Review it before posting.

## Environment

```text
dialect       tcl8.6 (Tcl 8.6, language, built-in)
tier          default: no tier named a dialect; the server's default environment
checked       document → directive → shebang → content → filename → languageId → folder → default (chose)
languageId    tcl
auto_path     (none)
installations (none)
spec packs    eda_cadence (bundled)
              eda_mentor (bundled)
              eda_microchip (bundled)
              eda_quartus (bundled)
              eda_synopsys (bundled)
              eda_xilinx (bundled)
              sdc_base (bundled)
              upf (bundled)
```

## Settings

```json
{
  "bigip_version": null,
  "disabled_diagnostics": [
    "IRULE2102",
    "W242"
  ],
  "docstring_style": "none",
  "extra_commands": [],
  "features": {
    "callHierarchy": true,
    "codeActions": true,
    "codeLens": true,
    "completion": true,
    "crossFileResolution": false,
    "declaration": true,
    "definition": true,
    "diagnostics": true,
    "documentHighlight": true,
    "documentLinks": true,
    "documentSymbols": true,
    "folding": true,
    "hover": true,
    "implementation": true,
    "inlayParameterHints": false,
    "inlayTypeHints": false,
    "linkedEditingRange": true,
    "references": true,
    "rename": true,
    "selectionRange": true,
    "semanticTokens": true,
    "signatureHelp": true,
    "typeDefinition": true,
    "workspaceFileOps": true,
    "workspaceSymbols": true,
    "xcDiagnostics": false
  },
  "iruleslx_plugins": [],
  "library_paths": [],
  "line_length": 120,
  "non_ascii_mode": null,
  "notifications_environment_kind": true,
  "optimiser_enabled": true,
  "optimiser_profile": "readability",
  "signature_help_disabled_commands": [],
  "spec_packs": [],
  "workspace_scan_max_files": 2000,
  "workspace_scan_persist_index": false
}
```

## Saved index

```json
{
  "activity": {
    "lastSpecTclLoad": null,
    "librariesSinceStart": {
      "analysed": 0,
      "restored": 0
    }
  },
  "configured": false,
  "diagnosticsOrigin": "liveSession",
  "disabledByEnvironment": false,
  "enabled": false,
  "lastScan": null,
  "limits": {
    "maxArtifactDatabases": 256,
    "maxArtifactMib": 256,
    "maxBuilds": 3,
    "maxLibraryDatabases": 32,
    "maxLibraryMib": 256,
    "maxPendingRows": 16384,
    "maxWorkspaceDatabases": 64,
    "maxWorkspaceMib": 512
  },
  "restoredDiagnosticsForRevision": false,
  "savedWorkspace": null,
  "supported": true
}
```

## Load tree

```text
main.tcl
  4:8 source <SCRATCH>/v3059/run1/L/H-twice/ext/src.tcl → unresolved: outsideWorkspace (<SCRATCH>/v3059/run1/L/H-twice/ext/src.tcl)
  5:8 source <SCRATCH>/v3059/run1/L/H-twice/alias/src.tcl → unresolved: outsideWorkspace (<SCRATCH>/v3059/run1/L/H-twice/alias/src.tcl)
  6:8 source <SCRATCH>/v3059/run1/L/H-twice/d/../ext/src.tcl → unresolved: outsideWorkspace (<SCRATCH>/v3059/run1/L/H-twice/d/../ext/src.tcl)
  7:7 auto_load outproc → unresolved: outsideWorkspace (out.tcl, relative to the directory of [external]/d978112dded24fe4930bb00b6acea67fb229109a2ba87ec49fdf8cf7a87760b7/tclIndex)
  7:7 auto_load outproc → unresolved: outsideWorkspace (out.tcl, relative to the directory of [external]/4dbb0bd34d2e2f9fd52a7cf1d644bb9df79ca7e98c4b42583780f1a02490ac7a/tclIndex)
```

## Files

### `main.tcl`

```tcl
lappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/ext/lib}
lappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/alias/lib}
lappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/d/../ext/lib}
source {<SCRATCH>/v3059/run1/L/H-twice/ext/src.tcl}
source {<SCRATCH>/v3059/run1/L/H-twice/alias/src.tcl}
source {<SCRATCH>/v3059/run1/L/H-twice/d/../ext/src.tcl}
puts [outproc]
srcproc 1 2
```

## Outputs

### Diagnostics

```json
[]
```

### Code lenses

```json
[]
```

### References

```json
[
  {
    "range": {
      "end": {
        "character": 12,
        "line": 0
      },
      "start": {
        "character": 5,
        "line": 0
      }
    },
    "uri": "[external]/4dbb0bd34d2e2f9fd52a7cf1d644bb9df79ca7e98c4b42583780f1a02490ac7a/out.tcl"
  },
  {
    "range": {
      "end": {
        "character": 12,
        "line": 0
      },
      "start": {
        "character": 5,
        "line": 0
      }
    },
    "uri": "[external]/d978112dded24fe4930bb00b6acea67fb229109a2ba87ec49fdf8cf7a87760b7/out.tcl"
  },
  {
    "range": {
      "end": {
        "character": 13,
        "line": 6
      },
      "start": {
        "character": 6,
        "line": 6
      }
    },
    "uri": "main.tcl"
  }
]
```

### Definition

```json
[
  {
    "range": {
      "end": {
        "character": 12,
        "line": 0
      },
      "start": {
        "character": 5,
        "line": 0
      }
    },
    "uri": "[external]/4dbb0bd34d2e2f9fd52a7cf1d644bb9df79ca7e98c4b42583780f1a02490ac7a/out.tcl"
  },
  {
    "range": {
      "end": {
        "character": 12,
        "line": 0
      },
      "start": {
        "character": 5,
        "line": 0
      }
    },
    "uri": "[external]/d978112dded24fe4930bb00b6acea67fb229109a2ba87ec49fdf8cf7a87760b7/out.tcl"
  }
]
```

### Hover

````json
{
  "contents": {
    "kind": "markdown",
    "value": "```tcl\nproc ::outproc {} {...}\n```"
  }
}
````

## Bundle

````json
{
  "environment": {
    "autoPath": [],
    "dialect": {
      "checked": [
        {
          "chose": false,
          "tier": "document"
        },
        {
          "chose": false,
          "tier": "directive"
        },
        {
          "chose": false,
          "tier": "shebang"
        },
        {
          "chose": false,
          "tier": "content"
        },
        {
          "chose": false,
          "tier": "filename"
        },
        {
          "chose": false,
          "tier": "languageId"
        },
        {
          "chose": false,
          "tier": "folder"
        },
        {
          "chose": true,
          "tier": "default"
        }
      ],
      "dialect": "tcl8.6",
      "evidence": "no tier named a dialect; the server's default environment",
      "languageId": "tcl",
      "tier": "default"
    },
    "environment": {
      "displayName": "Tcl 8.6",
      "id": "tcl8.6",
      "kind": "language",
      "provenance": "built-in"
    },
    "specPacks": [
      {
        "commands": 77,
        "files": [
          "eda_cadence.tclspec"
        ],
        "name": "eda_cadence",
        "tier": "bundled"
      },
      {
        "commands": 69,
        "files": [
          "eda_mentor.tclspec"
        ],
        "name": "eda_mentor",
        "tier": "bundled"
      },
      {
        "commands": 257,
        "files": [
          "eda_microchip.tclspec"
        ],
        "name": "eda_microchip",
        "tier": "bundled"
      },
      {
        "commands": 77,
        "files": [
          "eda_quartus.tclspec"
        ],
        "name": "eda_quartus",
        "tier": "bundled"
      },
      {
        "commands": 68,
        "files": [
          "eda_synopsys.tclspec"
        ],
        "name": "eda_synopsys",
        "tier": "bundled"
      },
      {
        "commands": 788,
        "files": [
          "eda_xilinx.tclspec"
        ],
        "name": "eda_xilinx",
        "tier": "bundled"
      },
      {
        "commands": 86,
        "files": [
          "sdc_base.tclspec"
        ],
        "name": "sdc_base",
        "tier": "bundled"
      },
      {
        "commands": 67,
        "files": [
          "upf.tclspec"
        ],
        "name": "upf",
        "tier": "bundled"
      }
    ],
    "tclInstallations": []
  },
  "generatedAt": "2026-12-18T00:03:21Z",
  "index": {
    "activity": {
      "lastSpecTclLoad": null,
      "librariesSinceStart": {
        "analysed": 0,
        "restored": 0
      }
    },
    "configured": false,
    "diagnosticsOrigin": "liveSession",
    "disabledByEnvironment": false,
    "enabled": false,
    "lastScan": null,
    "limits": {
      "maxArtifactDatabases": 256,
      "maxArtifactMib": 256,
      "maxBuilds": 3,
      "maxLibraryDatabases": 32,
      "maxLibraryMib": 256,
      "maxPendingRows": 16384,
      "maxWorkspaceDatabases": 64,
      "maxWorkspaceMib": 512
    },
    "restoredDiagnosticsForRevision": false,
    "savedWorkspace": null,
    "supported": true
  },
  "loadTree": {
    "edges": [
      {
        "cause": "source",
        "from": 0,
        "outcome": "unresolved",
        "reason": "outsideWorkspace",
        "site": {
          "column": 8,
          "line": 4,
          "path": "main.tcl"
        },
        "target": "<SCRATCH>/v3059/run1/L/H-twice/ext/src.tcl",
        "targetBase": "written",
        "to": null,
        "written": "<SCRATCH>/v3059/run1/L/H-twice/ext/src.tcl"
      },
      {
        "cause": "source",
        "from": 0,
        "outcome": "unresolved",
        "reason": "outsideWorkspace",
        "site": {
          "column": 8,
          "line": 5,
          "path": "main.tcl"
        },
        "target": "<SCRATCH>/v3059/run1/L/H-twice/alias/src.tcl",
        "targetBase": "written",
        "to": null,
        "written": "<SCRATCH>/v3059/run1/L/H-twice/alias/src.tcl"
      },
      {
        "cause": "source",
        "from": 0,
        "outcome": "unresolved",
        "reason": "outsideWorkspace",
        "site": {
          "column": 8,
          "line": 6,
          "path": "main.tcl"
        },
        "target": "<SCRATCH>/v3059/run1/L/H-twice/d/../ext/src.tcl",
        "targetBase": "written",
        "to": null,
        "written": "<SCRATCH>/v3059/run1/L/H-twice/d/../ext/src.tcl"
      },
      {
        "cause": "autoLoad",
        "command": "outproc",
        "from": 0,
        "outcome": "unresolved",
        "reason": "outsideWorkspace",
        "site": {
          "column": 7,
          "line": 7,
          "path": "main.tcl"
        },
        "target": "out.tcl",
        "targetBase": "tclIndex",
        "tclIndex": "[external]/d978112dded24fe4930bb00b6acea67fb229109a2ba87ec49fdf8cf7a87760b7/tclIndex",
        "to": null,
        "written": "outproc"
      },
      {
        "cause": "autoLoad",
        "command": "outproc",
        "from": 0,
        "outcome": "unresolved",
        "reason": "outsideWorkspace",
        "site": {
          "column": 7,
          "line": 7,
          "path": "main.tcl"
        },
        "target": "out.tcl",
        "targetBase": "tclIndex",
        "tclIndex": "[external]/4dbb0bd34d2e2f9fd52a7cf1d644bb9df79ca7e98c4b42583780f1a02490ac7a/tclIndex",
        "to": null,
        "written": "outproc"
      }
    ],
    "nodes": [
      {
        "dialect": "tcl8.6",
        "id": 0,
        "kind": "workspace",
        "path": "main.tcl",
        "sha256": "dcabecf9f595ccdeee1c5c73f18db1e645529f050d658a9794997da800bd28d9",
        "text": "lappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/ext/lib}\nlappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/alias/lib}\nlappend auto_path {<SCRATCH>/v3059/run1/L/H-twice/d/../ext/lib}\nsource {<SCRATCH>/v3059/run1/L/H-twice/ext/src.tcl}\nsource {<SCRATCH>/v3059/run1/L/H-twice/alias/src.tcl}\nsource {<SCRATCH>/v3059/run1/L/H-twice/d/../ext/src.tcl}\nputs [outproc]\nsrcproc 1 2\n"
      }
    ],
    "truncated": false
  },
  "minimized": null,
  "outputs": {
    "codeLenses": [],
    "definition": [
      {
        "range": {
          "end": {
            "character": 12,
            "line": 0
          },
          "start": {
            "character": 5,
            "line": 0
          }
        },
        "uri": "[external]/4dbb0bd34d2e2f9fd52a7cf1d644bb9df79ca7e98c4b42583780f1a02490ac7a/out.tcl"
      },
      {
        "range": {
          "end": {
            "character": 12,
            "line": 0
          },
          "start": {
            "character": 5,
            "line": 0
          }
        },
        "uri": "[external]/d978112dded24fe4930bb00b6acea67fb229109a2ba87ec49fdf8cf7a87760b7/out.tcl"
      }
    ],
    "diagnostics": [],
    "hover": {
      "contents": {
        "kind": "markdown",
        "value": "```tcl\nproc ::outproc {} {...}\n```"
      }
    },
    "references": [
      {
        "range": {
          "end": {
            "character": 12,
            "line": 0
          },
          "start": {
            "character": 5,
            "line": 0
          }
        },
        "uri": "[external]/4dbb0bd34d2e2f9fd52a7cf1d644bb9df79ca7e98c4b42583780f1a02490ac7a/out.tcl"
      },
      {
        "range": {
          "end": {
            "character": 12,
            "line": 0
          },
          "start": {
            "character": 5,
            "line": 0
          }
        },
        "uri": "[external]/d978112dded24fe4930bb00b6acea67fb229109a2ba87ec49fdf8cf7a87760b7/out.tcl"
      },
      {
        "range": {
          "end": {
            "character": 13,
            "line": 6
          },
          "start": {
            "character": 6,
            "line": 6
          }
        },
        "uri": "main.tcl"
      }
    ]
  },
  "request": {
    "file": "main.tcl",
    "includeLibraries": false,
    "minimize": null,
    "position": {
      "character": 6,
      "line": 6
    }
  },
  "schema": 1,
  "settings": {
    "effective": {
      "bigip_version": null,
      "disabled_diagnostics": [
        "IRULE2102",
        "W242"
      ],
      "docstring_style": "none",
      "extra_commands": [],
      "features": {
        "callHierarchy": true,
        "codeActions": true,
        "codeLens": true,
        "completion": true,
        "crossFileResolution": false,
        "declaration": true,
        "definition": true,
        "diagnostics": true,
        "documentHighlight": true,
        "documentLinks": true,
        "documentSymbols": true,
        "folding": true,
        "hover": true,
        "implementation": true,
        "inlayParameterHints": false,
        "inlayTypeHints": false,
        "linkedEditingRange": true,
        "references": true,
        "rename": true,
        "selectionRange": true,
        "semanticTokens": true,
        "signatureHelp": true,
        "typeDefinition": true,
        "workspaceFileOps": true,
        "workspaceSymbols": true,
        "xcDiagnostics": false
      },
      "iruleslx_plugins": [],
      "library_paths": [],
      "line_length": 120,
      "non_ascii_mode": null,
      "notifications_environment_kind": true,
      "optimiser_enabled": true,
      "optimiser_profile": "readability",
      "signature_help_disabled_commands": [],
      "spec_packs": [],
      "workspace_scan_max_files": 2000,
      "workspace_scan_persist_index": false
    },
    "files": []
  },
  "tclLsp": {
    "commit": "ed81f841",
    "profile": "debug",
    "version": "2.2.7-711+ged81f841"
  }
}
````
