# tcl-lsp issue report

- **File:** `vendor/src.tcl` at 1:7
- **tcl-lsp:** `2.2.7-711+ged81f841` (`debug` build)
- **Dialect:** `tcl8.6`, chosen by **default**: no tier named a dialect; the server's default environment
- **Load tree:** 1 file (1 workspace), 0 unresolved
- **Diagnostics:** 3 (`W211` ×1, `W214` ×2)
- **Generated:** 2026-12-17T23:57:28Z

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
vendor/src.tcl
```

## Files

### `vendor/src.tcl`

```tcl
proc srcproc {a b} { return $a }
namespace eval nsx { proc nsproc {a b} { return $a }
 namespace export nsproc }
set unused_ext 1
```

## Outputs

### Diagnostics

```json
[
  {
    "code": "W214",
    "message": "Parameter 'b' of proc '::srcproc' is unused",
    "range": {
      "end": {
        "character": 17,
        "line": 0
      },
      "start": {
        "character": 16,
        "line": 0
      }
    },
    "severity": 4,
    "source": "tcl-lsp",
    "tags": [
      1
    ]
  },
  {
    "code": "W214",
    "message": "Parameter 'b' of proc '::nsx::nsproc' is unused",
    "range": {
      "end": {
        "character": 37,
        "line": 1
      },
      "start": {
        "character": 36,
        "line": 1
      }
    },
    "severity": 4,
    "source": "tcl-lsp",
    "tags": [
      1
    ]
  },
  {
    "code": "W211",
    "message": "Variable 'unused_ext' is set but never used",
    "range": {
      "end": {
        "character": 14,
        "line": 3
      },
      "start": {
        "character": 4,
        "line": 3
      }
    },
    "severity": 4,
    "source": "tcl-lsp",
    "tags": [
      1
    ]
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
        "character": 12,
        "line": 0
      },
      "start": {
        "character": 5,
        "line": 0
      }
    },
    "title": "1 reference"
  },
  {
    "command": "tcl-lsp.showReferences",
    "range": {
      "end": {
        "character": 32,
        "line": 1
      },
      "start": {
        "character": 26,
        "line": 1
      }
    },
    "title": "2 references"
  }
]
```

### References

```json
[
  {
    "range": {
      "end": {
        "character": 7,
        "line": 6
      },
      "start": {
        "character": 0,
        "line": 6
      }
    },
    "uri": "main.tcl"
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
    "uri": "vendor/src.tcl"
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
    "uri": "vendor/src.tcl"
  }
]
```

### Hover

````json
{
  "contents": {
    "kind": "markdown",
    "value": "```tcl\nproc ::srcproc {a b} {...}\n```"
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
  "generatedAt": "2026-12-17T23:57:28Z",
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
    "edges": [],
    "nodes": [
      {
        "dialect": "tcl8.6",
        "id": 0,
        "kind": "workspace",
        "path": "vendor/src.tcl",
        "sha256": "de84f8c86f8f335201d2a44ee1a19728f73087c774754592e80ab21f4e6b5a79",
        "text": "proc srcproc {a b} { return $a }\nnamespace eval nsx { proc nsproc {a b} { return $a }\n namespace export nsproc }\nset unused_ext 1\n"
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
            "character": 12,
            "line": 0
          },
          "start": {
            "character": 5,
            "line": 0
          }
        },
        "title": "1 reference"
      },
      {
        "command": "tcl-lsp.showReferences",
        "range": {
          "end": {
            "character": 32,
            "line": 1
          },
          "start": {
            "character": 26,
            "line": 1
          }
        },
        "title": "2 references"
      }
    ],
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
        "uri": "vendor/src.tcl"
      }
    ],
    "diagnostics": [
      {
        "code": "W214",
        "message": "Parameter 'b' of proc '::srcproc' is unused",
        "range": {
          "end": {
            "character": 17,
            "line": 0
          },
          "start": {
            "character": 16,
            "line": 0
          }
        },
        "severity": 4,
        "source": "tcl-lsp",
        "tags": [
          1
        ]
      },
      {
        "code": "W214",
        "message": "Parameter 'b' of proc '::nsx::nsproc' is unused",
        "range": {
          "end": {
            "character": 37,
            "line": 1
          },
          "start": {
            "character": 36,
            "line": 1
          }
        },
        "severity": 4,
        "source": "tcl-lsp",
        "tags": [
          1
        ]
      },
      {
        "code": "W211",
        "message": "Variable 'unused_ext' is set but never used",
        "range": {
          "end": {
            "character": 14,
            "line": 3
          },
          "start": {
            "character": 4,
            "line": 3
          }
        },
        "severity": 4,
        "source": "tcl-lsp",
        "tags": [
          1
        ]
      }
    ],
    "hover": {
      "contents": {
        "kind": "markdown",
        "value": "```tcl\nproc ::srcproc {a b} {...}\n```"
      }
    },
    "references": [
      {
        "range": {
          "end": {
            "character": 7,
            "line": 6
          },
          "start": {
            "character": 0,
            "line": 6
          }
        },
        "uri": "main.tcl"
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
        "uri": "vendor/src.tcl"
      }
    ]
  },
  "request": {
    "file": "vendor/src.tcl",
    "includeLibraries": false,
    "minimize": null,
    "position": {
      "character": 6,
      "line": 0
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
