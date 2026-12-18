# tcl-lsp issue report

- **File:** `main.tcl` at 5:8
- **tcl-lsp:** `2.2.7-711+ged81f841` (`debug` build)
- **Dialect:** `tcl8.6`, chosen by **default**: no tier named a dialect; the server's default environment
- **Load tree:** 2 files (1 library, 1 workspace), 3 unresolved
- **Diagnostics:** 0
- **Generated:** 2026-12-18T00:14:02Z

> The report contains the source of the named file and of every workspace file its load tree reads, but no other workspace file. Library files are listed by path, version and hash unless you ask for their text. Paths are made relative to the workspace (your home directory becomes ~), and no environment variables or credentials are included. Review it before posting.

## Environment

```text
dialect       tcl8.6 (Tcl 8.6, language, built-in)
tier          default: no tier named a dialect; the server's default environment
checked       document → directive → shebang → content → filename → languageId → folder → default (chose)
languageId    tcl
auto_path     /opt/tcl3059-ext/other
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
  "library_paths": [
    "/opt/tcl3059-ext/lib",
    "/opt/tcl3059-ext/other"
  ],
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

`.tcl-lsp.ini`

```ini
[project]
libraryPaths = /opt/tcl3059-ext/lib
  /opt/tcl3059-ext/other
description = secret: /opt/tcl3059-ext/x; user root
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
  2:1 package require pk 1.0 → pk/pk.tcl (library pk 1.0) [pk 1.0 via pkgIndex pk/pkgIndex.tcl]
  3:8 source /opt/tcl3059-ext/src.tcl → unresolved: outsideWorkspace (/opt/tcl3059-ext/src.tcl)
  4:18 namespace import ::nsx::nsproc → unresolved: namespaceNotFound
  5:7 auto_load outproc → unresolved: outsideWorkspace (out.tcl, relative to the directory of [external]/939ca7acefe561b89fe7d25ee403b245d0993f2431c88397cb8d275735377db5/tclIndex)
```

## Files

### `main.tcl`

```tcl
lappend auto_path {/opt/tcl3059-ext/lib}
package require pk 1.0
source {/opt/tcl3059-ext/src.tcl}
namespace import ::nsx::nsproc
puts [outproc]
pkproc 1
srcproc 2
nsproc 3
```

### Listed, not included

```text
pk/pk.tcl  library pk 1.0  sha256:ef5163f1836c6b4cfa00a0ba2bb662cb9bc54024460169e656f1d2638737178d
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
    "uri": "[external]/939ca7acefe561b89fe7d25ee403b245d0993f2431c88397cb8d275735377db5/out.tcl"
  },
  {
    "range": {
      "end": {
        "character": 13,
        "line": 4
      },
      "start": {
        "character": 6,
        "line": 4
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
    "uri": "[external]/939ca7acefe561b89fe7d25ee403b245d0993f2431c88397cb8d275735377db5/out.tcl"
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
    "autoPath": [
      "/opt/tcl3059-ext/other"
    ],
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
  "generatedAt": "2026-12-18T00:14:02Z",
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
        "cause": "packageRequire",
        "from": 0,
        "outcome": "read",
        "package": {
          "declaredBy": "pk/pkgIndex.tcl",
          "exact": false,
          "name": "pk",
          "requested": "1.0",
          "resolution": "pkgIndex",
          "version": "1.0"
        },
        "site": {
          "column": 1,
          "line": 2,
          "path": "main.tcl"
        },
        "to": 1,
        "written": "pk"
      },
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
        "target": "/opt/tcl3059-ext/src.tcl",
        "targetBase": "written",
        "to": null,
        "written": "/opt/tcl3059-ext/src.tcl"
      },
      {
        "cause": "namespaceImport",
        "from": 0,
        "outcome": "unresolved",
        "pattern": "::nsx::nsproc",
        "reason": "namespaceNotFound",
        "site": {
          "column": 18,
          "line": 4,
          "path": "main.tcl"
        },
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
          "line": 5,
          "path": "main.tcl"
        },
        "target": "out.tcl",
        "targetBase": "tclIndex",
        "tclIndex": "[external]/939ca7acefe561b89fe7d25ee403b245d0993f2431c88397cb8d275735377db5/tclIndex",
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
        "sha256": "0cea20d3152c423226f6e444264406ef98dd7b3f28cb87034a56c277302b9396",
        "text": "lappend auto_path {/opt/tcl3059-ext/lib}\npackage require pk 1.0\nsource {/opt/tcl3059-ext/src.tcl}\nnamespace import ::nsx::nsproc\nputs [outproc]\npkproc 1\nsrcproc 2\nnsproc 3\n"
      },
      {
        "id": 1,
        "kind": "library",
        "library": "pk",
        "path": "pk/pk.tcl",
        "sha256": "ef5163f1836c6b4cfa00a0ba2bb662cb9bc54024460169e656f1d2638737178d",
        "version": "1.0"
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
        "uri": "[external]/939ca7acefe561b89fe7d25ee403b245d0993f2431c88397cb8d275735377db5/out.tcl"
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
        "uri": "[external]/939ca7acefe561b89fe7d25ee403b245d0993f2431c88397cb8d275735377db5/out.tcl"
      },
      {
        "range": {
          "end": {
            "character": 13,
            "line": 4
          },
          "start": {
            "character": 6,
            "line": 4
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
      "line": 4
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
      "library_paths": [
        "/opt/tcl3059-ext/lib",
        "/opt/tcl3059-ext/other"
      ],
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
    "files": [
      {
        "ini": "[project]\nlibraryPaths = /opt/tcl3059-ext/lib\n  /opt/tcl3059-ext/other\ndescription = secret: /opt/tcl3059-ext/x; user root\n",
        "layer": "project",
        "path": ".tcl-lsp.ini"
      }
    ]
  },
  "tclLsp": {
    "commit": "ed81f841",
    "profile": "debug",
    "version": "2.2.7-711+ged81f841"
  }
}
````
