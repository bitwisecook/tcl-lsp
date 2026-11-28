# Non-ASCII UTF-8 in iRule source on 21.1

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. Part of the answer to
[plan Q28](../../docs/work/name-handling/plan.md) and bigip-name-checks section 6 item 11; the question file is
[questions/string-character-model.md](questions/string-character-model.md).

## Method

Each character was written as UTF-8 (hexadecimal in the second column) into three one-line rules, a quoted `set`, a
braced `set` and a comment line before the handler:

```text
ltm rule /Common/bnc_ru {
when RULE_INIT { set s "CHAR" }
}
ltm rule /Common/bnc_ru {
when RULE_INIT { set s {CHAR} }
}
ltm rule /Common/bnc_ru {
# CHAR
when RULE_INIT { log local0. x }
}
```

and checked with `tmsh -q load sys config merge file FILE verify` (no configuration written). A hexadecimal dump of
one file on the appliance showed the bytes arrived unchanged (`22 c3 a9 22` for the quoted `é`). The same refusal
occurred with `LANG`/`LC_ALL` set to `C`, `en_US.UTF-8` and `en_US.ISO-8859-1` for the `tmsh` process.

## Result

Every 2- and 3-byte UTF-8 character was refused in all three positions, comment included, with the loader message
`[braces are required around the expression]` quoting the whole `when` block. Every 4-byte character was accepted.

```text
é c3a9 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
ñ c3b1 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
ß c39f quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
À c380 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
ÿ c3bf quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
Ā c480 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
ü c3bc quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
¡ c2a1 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
© c2a9 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
° c2b0 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
µ c2b5 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
¿ c2bf quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
€ e282ac quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
中 e4b8ad quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
あ e38182 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
한 ed959c quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
☃ e29883 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
✓ e29c93 quoted-set:rc=1(braces are required around the expression) braced-set:rc=1(braces are required around the expression) comment:rc=1(braces are required around the expression)
😀 f09f9880 quoted-set:rc=0 braced-set:rc=0 comment:rc=0
🎉 f09f8e89 quoted-set:rc=0 braced-set:rc=0 comment:rc=0
𝄞 f09d849e quoted-set:rc=0 braced-set:rc=0 comment:rc=0
absent-after: True
```

The same texts submitted through iControl REST (`POST /mgmt/tm/ltm/rule`, `apiAnonymous`) gave a different pattern:
`é` and `😀` were refused with `can't parse TCL script beginning with` ending at the character, while `中` was
accepted and `string length` of it logged `2`
([REST runs](../tcl/bigip-bq-source-literal-utf8-rest-latin-2-byte.md)). The REST path re-encodes the JSON string, so
its bytes at the loader were not observed. An accepted 4-byte literal counts 4 characters in TMM
([literal run](../tcl/bigip-bq-source-literal-utf8-astral-4-byte.md)), as do the same four bytes arriving in a header
value ([header run](../tcl/bigip-bq-string-length-header-astral.md)).
