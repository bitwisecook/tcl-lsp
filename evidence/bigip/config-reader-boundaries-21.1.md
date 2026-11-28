# Configuration-reader boundaries on 21.1: a brace in a quoted name, an interior quote in a rule word

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. Answers the
config-reader half of bigip-name-checks section 6 item 7 ([question](questions/apl-callback-boundaries.md)): the
native editor and tree-sitter configuration readers disagree on these boundaries.

## Inputs

Three fragments, each merged with `tmsh load sys config merge file` on its own:

```text
ltm data-group internal "/Common/bnc_dg{open" {
    records { a { data one } }
    type string
}
ltm data-group internal /Common/bnc_dg_sibling {
    records { b { data two } }
    type string
}
ltm rule /Common/bnc_rq7a {
when RULE_INIT { set x a"; log local0. "BNCq7|bare|$x" }
}
ltm rule /Common/bnc_rq7b {
when RULE_INIT { set x {a"}; log local0. "BNCq7|braced|$x" }
}
```

## Transcript

```text
$ tmsh -q load sys config merge file /var/tmp/bnc_q7A.conf
Loading configuration...
  /var/tmp/bnc_q7A.conf
01070088:3: The requested object name (/Common/bnc_dg{open) is invalid.
Unexpected Error: Loading configuration process failed.
rc=1
LOG 
$ tmsh -q load sys config merge file /var/tmp/bnc_q7B.conf
Loading configuration...
  /var/tmp/bnc_q7B.conf
rc=0
LOG BNCq7|bare|a" | BNCq7|bare|a" | BNCq7|bare|a" | BNCq7|bare|a"
$ tmsh -q load sys config merge file /var/tmp/bnc_q7C.conf
Loading configuration...
  /var/tmp/bnc_q7C.conf
rc=0
LOG BNCq7|braced|a" | BNCq7|braced|a" | BNCq7|braced|a" | BNCq7|braced|a"
$ tmsh -q list ltm data-group internal one-line | grep -E "bnc_dg"
rc=1
$ tmsh -q list ltm rule /Common/bnc_rq7a /Common/bnc_rq7b
ltm rule bnc_rq7a {
when RULE_INIT { set x a"; log local0. "BNCq7|bare|$x" }
}
ltm rule bnc_rq7b {
when RULE_INIT { set x {a"}; log local0. "BNCq7|braced|$x" }
}
rc=0
$ tmsh -q save sys config file /var/tmp/bnc_q7_saved.scf no-passphrase >/dev/null; grep -n -A4 -E "bnc_dg|bnc_rq7" /var/tmp/bnc_q7_saved.scf; rm -f /var/tmp/bnc_q7_saved.scf /var/tmp/bnc_q7_saved.scf.tar
2941:ltm rule /Common/bnc_rq7a {
2942-when RULE_INIT { set x a"; log local0. "BNCq7|bare|$x" }
2943-}
2944:ltm rule /Common/bnc_rq7b {
2945-when RULE_INIT { set x {a"}; log local0. "BNCq7|braced|$x" }
2946-}
2947-ltm virtual /Common/__tcl_lsp_evtflow_efe_apm_allow_vs {
2948-    destination /Common/192.168.9.24:18603
rc=0
$ tmsh -q delete ltm data-group internal "/Common/bnc_dg{open"
Syntax Error: "open" unknown property
rc=1
$ tmsh -q delete ltm data-group internal /Common/bnc_dg_sibling
01020036:3: The requested value list (/Common/bnc_dg_sibling) was not found.
rc=1
$ tmsh -q delete ltm rule /Common/bnc_rq7a
rc=0
$ tmsh -q delete ltm rule /Common/bnc_rq7b
rc=0
$ tmsh -q list ltm data-group internal one-line | grep -c bnc_dg; tmsh -q list ltm rule /Common/bnc_rq7a /Common/bnc_rq7b; rm -f /var/tmp/bnc_q7?.conf
0
rc=0
```

## Result

- A quoted object name containing `{` is refused by mcpd (`01070088:3: The requested object name (/Common/bnc_dg{open) is
  invalid.`); the whole merge fails, so the following sibling stanza is not created either. tmsh's own command line cannot
  even name it (`"open" unknown property`).
- An iRule bare word with an interior quote (`set x a"`) loads and runs; `$x` is `a"` on every TMM, the same as the braced
  `{a"}`. The tmsh configuration reader therefore treats the rule body as one brace-balanced block and does not
  pair the quote.
- `tmsh save sys config file …` writes both rules back byte for byte (the saved file was written under `/var/tmp` and
  removed; the startup configuration was not saved). All objects were deleted and proved absent.
