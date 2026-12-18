# tcl-lsp issue report

- **File:** `main.tcl` at 6:8
- **tcl-lsp:** `2.2.7-711+ged81f841` (`debug` build)
- **Dialect:** `tcl8.6`, chosen by **default**: no tier named a dialect; the server's default environment
- **Load tree:** 1 file (1 workspace), 4 unresolved
- **Diagnostics:** 2 (`W300` ×2)
- **Generated:** 2026-12-18T00:04:45Z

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
  3:8 source [file join $d .. ext src.tcl] → unresolved: outsideWorkspace (../ext/src.tcl)
  4:8 source ${d}/../ext/src.tcl → unresolved: outsideWorkspace (../ext/src.tcl)
  5:18 namespace import ::nsx::nsproc → unresolved: outsideWorkspace (out.tcl, relative to the directory of [external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/tclIndex)
  6:7 auto_load outproc → unresolved: outsideWorkspace (out.tcl, relative to the directory of [external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/tclIndex)
```

## Files

### `main.tcl`

```tcl
lappend auto_path {<SCRATCH>/v3059/run1/L/K-misc/ext/lib}
set d [file dirname [info script]]
source [file join $d .. ext src.tcl]
source $d/../ext/src.tcl
namespace import ::nsx::nsproc
puts [outproc 1 2 3]
srcproc 1
nsproc 1 2
proc dup {} {}
```

## Outputs

### Diagnostics

```json
[
  {
    "code": "W300",
    "message": "source with a dynamic path (variable or command substitution) executes arbitrary Tcl code. Ensure the path is not influenced by untrusted input.",
    "range": {
      "end": {
        "character": 35,
        "line": 2
      },
      "start": {
        "character": 7,
        "line": 2
      }
    },
    "severity": 2,
    "source": "tcl-lsp"
  },
  {
    "code": "W300",
    "message": "source with a dynamic path (variable or command substitution) executes arbitrary Tcl code. Ensure the path is not influenced by untrusted input.",
    "range": {
      "end": {
        "character": 24,
        "line": 3
      },
      "start": {
        "character": 7,
        "line": 3
      }
    },
    "severity": 2,
    "source": "tcl-lsp"
  }
]
```

### Code lenses

```json
[
  {
    "command": "tcl-lsp.showReferences",
    "range": {
      "end": {
        "character": 8,
        "line": 8
      },
      "start": {
        "character": 5,
        "line": 8
      }
    },
    "title": "0 references"
  }
]
```

### References

```json
[
  {
    "range": {
      "end": {
        "character": 12,
        "line": 2
      },
      "start": {
        "character": 5,
        "line": 2
      }
    },
    "uri": "[external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/out.tcl"
  },
  {
    "range": {
      "end": {
        "character": 13,
        "line": 5
      },
      "start": {
        "character": 6,
        "line": 5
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
        "line": 2
      },
      "start": {
        "character": 5,
        "line": 2
      }
    },
    "uri": "[external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/out.tcl"
  }
]
```

### Hover

````json
{
  "contents": {
    "kind": "markdown",
    "value": "```tcl\nproc ::outproc {} {...}\n```\n\noutproc: reads /home/alice/secret-project/data.txt for host build01.corp.example\nauthor: alice"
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
  "generatedAt": "2026-12-18T00:04:45Z",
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
          "line": 3,
          "path": "main.tcl"
        },
        "target": "../ext/src.tcl",
        "to": null,
        "written": "[file join $d .. ext src.tcl]"
      },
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
        "target": "../ext/src.tcl",
        "to": null,
        "written": "${d}/../ext/src.tcl"
      },
      {
        "cause": "namespaceImport",
        "command": "::nsx::nsproc",
        "from": 0,
        "outcome": "unresolved",
        "pattern": "::nsx::nsproc",
        "reason": "outsideWorkspace",
        "site": {
          "column": 18,
          "line": 5,
          "path": "main.tcl"
        },
        "target": "out.tcl",
        "targetBase": "tclIndex",
        "tclIndex": "[external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/tclIndex",
        "to": null,
        "written": "::nsx::nsproc"
      },
      {
        "cause": "autoLoad",
        "command": "outproc",
        "from": 0,
        "outcome": "unresolved",
        "reason": "outsideWorkspace",
        "site": {
          "column": 7,
          "line": 6,
          "path": "main.tcl"
        },
        "target": "out.tcl",
        "targetBase": "tclIndex",
        "tclIndex": "[external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/tclIndex",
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
        "sha256": "2e24a689fc57cb498062f332bf2c34be42493877d27c17071a9772e47c87b4a0",
        "text": "lappend auto_path {<SCRATCH>/v3059/run1/L/K-misc/ext/lib}\nset d [file dirname [info script]]\nsource [file join $d .. ext src.tcl]\nsource $d/../ext/src.tcl\nnamespace import ::nsx::nsproc\nputs [outproc 1 2 3]\nsrcproc 1\nnsproc 1 2\nproc dup {} {}\n"
      }
    ],
    "truncated": false
  },
  "minimized": null,
  "outputs": {
    "codeLenses": [
      {
        "command": "tcl-lsp.showReferences",
        "range": {
          "end": {
            "character": 8,
            "line": 8
          },
          "start": {
            "character": 5,
            "line": 8
          }
        },
        "title": "0 references"
      }
    ],
    "definition": [
      {
        "range": {
          "end": {
            "character": 12,
            "line": 2
          },
          "start": {
            "character": 5,
            "line": 2
          }
        },
        "uri": "[external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/out.tcl"
      }
    ],
    "diagnostics": [
      {
        "code": "W300",
        "message": "source with a dynamic path (variable or command substitution) executes arbitrary Tcl code. Ensure the path is not influenced by untrusted input.",
        "range": {
          "end": {
            "character": 35,
            "line": 2
          },
          "start": {
            "character": 7,
            "line": 2
          }
        },
        "severity": 2,
        "source": "tcl-lsp"
      },
      {
        "code": "W300",
        "message": "source with a dynamic path (variable or command substitution) executes arbitrary Tcl code. Ensure the path is not influenced by untrusted input.",
        "range": {
          "end": {
            "character": 24,
            "line": 3
          },
          "start": {
            "character": 7,
            "line": 3
          }
        },
        "severity": 2,
        "source": "tcl-lsp"
      }
    ],
    "hover": {
      "contents": {
        "kind": "markdown",
        "value": "```tcl\nproc ::outproc {} {...}\n```\n\noutproc: reads /home/alice/secret-project/data.txt for host build01.corp.example\nauthor: alice"
      }
    },
    "references": [
      {
        "range": {
          "end": {
            "character": 12,
            "line": 2
          },
          "start": {
            "character": 5,
            "line": 2
          }
        },
        "uri": "[external]/fcfe82b3f432d01098adc518564e670b668e53a1b1d9c11dac0275c79b7ee77d/out.tcl"
      },
      {
        "range": {
          "end": {
            "character": 13,
            "line": 5
          },
          "start": {
            "character": 6,
            "line": 5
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
      "character": 7,
      "line": 5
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
