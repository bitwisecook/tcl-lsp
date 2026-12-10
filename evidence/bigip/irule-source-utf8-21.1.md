# Non-ASCII UTF-8 in iRule source on 21.1

Measured on 28 November 2026 on the BIG-IP VE lab guest, BIG-IP 21.1.0.1 build 0.0.26. Part of the answer to
plan Q28 (on the `bigip-21-question-answers` branch) and bigip-name-checks section 6 item 11; the question file is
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
([REST runs](../tcl/bigip-bq-source-literal-utf8-rest-latin-2-byte.md)). The REST path's `\u` escapes do not deliver the character (see below). An accepted 4-byte literal counts 4 characters in TMM
([literal run](../tcl/bigip-bq-source-literal-utf8-astral-4-byte.md)), as do the same four bytes arriving in a header
value ([header run](../tcl/bigip-bq-string-length-header-astral.md)).

## Why REST seemed to accept `中`

Each character was sent through iControl REST (`POST /mgmt/tm/ltm/rule` on the appliance's local port, `Content-Type:
application/json; charset=utf-8`) as `when RULE_INIT { set s "CHAR" }`, once with the JSON string escaped to `\uXXXX`
(`escaped`) and once as raw UTF-8 (`raw`). For an accepted rule, `stored` is the hexadecimal of the rule's first line as
`tmsh list` then printed; the rule was deleted after each attempt.

```text
e-acute c3a9 escaped: HTTP 400 stored= can't parse TCL script beginning with when RULE_INIT { set s " 
e-acute c3a9 raw: HTTP 400 stored= 01070151:3: Rule [/Common/bnc_rrest] error: /Common/bnc_rrest:1: error: [braces are requir
cjk e4b8ad escaped: HTTP 200 stored=7768656e2052554c455f494e4954207b20736574207320220c0722207d0a 
cjk e4b8ad raw: HTTP 400 stored= 01070151:3: Rule [/Common/bnc_rrest] error: /Common/bnc_rrest:1: error: [braces are requir
emoji f09f9880 escaped: HTTP 400 stored= can't parse TCL script beginning with when RULE_INIT { set s "<0x00><0x04>	  
emoji f09f9880 raw: HTTP 200 stored=7768656e2052554c455f494e4954207b2073657420732022f09f988022207d0a 
snowman e29883 escaped: HTTP 200 stored=7768656e2052554c455f494e4954207b20736574207320220a 
snowman e29883 raw: HTTP 400 stored= 01070151:3: Rule [/Common/bnc_rrest] error: /Common/bnc_rrest:1: error: [braces are requir
```

Raw UTF-8 through REST behaves exactly like tmsh: 2- and 3-byte characters are refused, the 4-byte one is accepted and stored
intact. The `\u` escape path does not deliver the character: `é` arrives as the single byte `e9` (an unparseable script),
`中` arrives as the bytes `0c 07`, `☃` cuts the stored text off at the character, and the escaped surrogate pair for `😀` is
refused. The earlier REST "acceptance" of `中` was the acceptance of two control bytes, not of the character.
