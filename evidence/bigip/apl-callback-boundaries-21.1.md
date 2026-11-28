# APL choice callbacks: a `]` inside a braced word, list results and an `optional` expression on 21.1

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. Answers the APL half
of bigip-name-checks section 6 item 7 ([question](questions/apl-callback-boundaries.md)).

## Method

Each template below was merged with `tmsh load sys config merge file` (import outcome recorded), then selected on the
Configuration Utility's iApps › Application Services › Create form in Chrome without submitting. The rendered
`var__probe__sel` options, the selected value and the computed visibility of the `var__probe__shown` field were read
from the form's DOM; for `bnc_aplb4` the option `yes` was then selected and visibility read again. The templates were
deleted afterwards and proved absent.

## Templates and results

`bnc_aplb1`, a callback returning `[list {]} yes]`: imported. One option, `\] yes` (the list's string form); the
`optional` field is hidden.

```text
sys application template /Common/bnc_aplb1 {
  actions { definition {
    implementation {
# probe only
    }
    presentation {
section probe {
    choice sel tcl { return [list {]} yes] }
    optional ( probe.sel == "yes" ) {
        string shown default "visible-after-brace"
    }
}

    }
  } }
}
```

`bnc_aplb2`, the simple control returning `[list x yes]`: imported. One option, `x yes`; the field is hidden.

```text
sys application template /Common/bnc_aplb2 {
  actions { definition {
    implementation {
# probe only
    }
    presentation {
section probe {
    choice sel tcl { return [list x yes] }
    optional ( probe.sel == "yes" ) {
        string shown default "visible-control"
    }
}

    }
  } }
}
```

`bnc_aplb4`, the same list joined with newlines: imported. Two options, `]` and `yes`, `]` selected and the field
hidden; after selecting `yes` the field is visible with its default `visible-newline`.

```text
sys application template /Common/bnc_aplb4 {
  actions { definition {
    implementation {
# probe only
    }
    presentation {
section probe {
    choice sel tcl { return [join [list {]} yes] "\n"] }
    optional ( probe.sel == "yes" ) {
        string shown default "visible-newline"
    }
}

    }
  } }
}
```

`bnc_aplb3`, the bracketed Tcl inside the `optional` expression itself: refused at import.

```text
sys application template /Common/bnc_aplb3 {
  actions { definition {
    implementation {
# probe only
    }
    presentation {
section probe {
    choice sel default "yes" {"yes", "no"}
    optional ( [list {]} yes] == "yes" ) {
        string shown default "visible-expr"
    }
}

    }
  } }
}
```

```text
Loading configuration...
  /var/tmp/bnc_7dfadb67.conf
01070734:3: Configuration error: 
/Common/bnc_aplb3: line 3,16: Invalid character ([)
/Common/bnc_aplb3: line 3,23: Invalid character (])
/Common/bnc_aplb3: line 3,29: Invalid character (])
/Common/bnc_aplb3: line 3,16: error 3: No viable alternative at input '['
/Common/bnc_aplb3: line 3,16: error 10: Missing IDENT

Unexpected Error: Loading configuration process failed.
```

## What it shows

- The APL reader bounds a `tcl { … }` callback body with Tcl brace rules: a `]` inside a braced word does not end it,
  and the callback runs.
- A choice callback's result is split into options on newlines, not as a Tcl list: `[list a b]` is one option.
- An `optional ( … )` expression is APL, not Tcl; brackets in it are refused by the APL parser.
