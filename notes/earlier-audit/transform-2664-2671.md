2664
Minifier inserts spaces into a braced Arabic variable name in an expression
Default and compact minification insert spaces between the Arabic letters of a variable name inside a braced expression. The original prints 1 and the rewrite tries to read a different name.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

Save the original below as UTF-8 in `repro.tcl`. Execute the original and the generated file with the same interpreter, using the matching tool profile.

```sh
tcl minify --dialect tcl8.6 repro.tcl > rewritten.tcl
LC_ALL=C.utf8 tclsh repro.tcl
LC_ALL=C.utf8 tclsh rewritten.tcl
```

Original UTF-8 source

```tcl
set {متغير} yes
puts [expr {${متغير} eq "yes"}]
```

Actual minify output under `tcl8.6`

```tcl
set {متغير} yes;puts [expr {${م ت غ ي ر} eq "yes"}]
```

## Oracle results

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| format | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "1\n" | exit 0, stdout "1\n" |
| minify | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "1\n" | exit 1, stdout "", stderr "can't read \"م ت غ ي ر\": no such variable" |
| compact | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "1\n" | exit 1, stdout "", stderr "can't read \"م ت غ ي ر\": no such variable" |
| compact-isolated | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "1\n" | exit 1, stdout "", stderr "can't read \"م ت غ ي ر\": no such variable" |

The table uses `LC_ALL=C.utf8` and matched dialect profiles for C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. It also includes C Tcl 8.6.18 with `TCL_UTF_MAX=6`, Jim 0.81 with UTF-8 enabled and Jim 0.84 with UTF-8 disabled. Error text is the first stderr line with script paths removed.

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/minify.rs#L3463)

Related to the same expression-whitespace pass in [#2628](https://github.com/bitwisecook/tcl-lsp/issues/2628). This witness changes the name passed to the variable lookup. The output shows U+0020 between its Arabic letters.

2665
Compact minifier renames parameters while leaving braced references at the old name
Compact minification changes a formal name to a and leaves its braced use unchanged. Japanese, kana, Hebrew, Arabic, emoji, flag, and combining-mark names reproduce. The ASCII braced-reference control reproduces too, while the unbraced ASCII control passes.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

Save the original below as UTF-8 in `repro.tcl`. Execute the original and the generated file with the same interpreter, using the matching tool profile.

```sh
tcl minify --dialect tcl8.6 --compact repro.tcl > rewritten.tcl
LC_ALL=C.utf8 tclsh repro.tcl
LC_ALL=C.utf8 tclsh rewritten.tcl
```

Original UTF-8 source

```tcl
proc p {{変数名}} {
 return ${変数名}
}
puts [p value]
```

Actual compact output under `tcl8.6`

```tcl
proc p {{a}} {return ${変数名}};puts [p value]
```

## Oracle results

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| minify | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "value\n" | exit 0, stdout "value\n" |
| compact | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "value\n" | exit 1, stdout "", stderr "can't read \"変数名\": no such variable" |
| compact-isolated | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "value\n" | exit 1, stdout "", stderr "can't read \"変数名\": no such variable" |
| aggressive | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "value\n" | exit 0, stdout "value\n" |

The table uses `LC_ALL=C.utf8` and matched dialect profiles for C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. It also includes C Tcl 8.6.18 with `TCL_UTF_MAX=6`, Jim 0.81 with UTF-8 enabled and Jim 0.84 with UTF-8 disabled. Error text is the first stderr line with script paths removed.

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/minify.rs#L1432)

Related to [#2629](https://github.com/bitwisecook/tcl-lsp/issues/2629), which covers the special variadic parameter `args`. The ASCII control `proc p {longname} {return ${longname}}` with a call to `p value` also fails when the braced reference is retained.

2666
Minifier removes the variable boundary before a Unicode suffix in Jim
Default and compact minification unbrace a variable before an emoji, a combining mark, a variation selector, a skin-tone modifier, or a ZWJ sequence. The new token names another variable in every tested Jim build. For the emoji witness the original prints A😀 twice and the rewritten script prints WRONG twice.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

Save the original below as UTF-8 in `repro.tcl`. Execute the original and the generated file with the same interpreter, using the matching tool profile.

```sh
tcl minify --dialect jim repro.tcl > rewritten.tcl
LC_ALL=C.utf8 jimsh repro.tcl
LC_ALL=C.utf8 jimsh rewritten.tcl
```

Original UTF-8 source

```tcl
set a A
set {a😀} WRONG
puts "${a}😀"
puts ${a}😀
```

Actual minify output under `jim`

```tcl
set a A;set {a😀} WRONG;puts $a😀;puts $a😀
```

## Oracle results

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| format | 8.4.20, 8.5.19 | pass | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" |
| minify | 8.4.20, 8.5.19 | pass | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" |
| compact | 8.4.20, 8.5.19 | pass | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" |
| compact-isolated | 8.4.20, 8.5.19 | pass | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" | exit 0, stdout "Að^_^X^@\nAð^_^X^@\n" |
| format | 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "A😀\nA😀\n" | exit 0, stdout "A😀\nA😀\n" |
| minify | 8.6.18, 9.0.4, 9.1.0, 8.6.18 UCS-4 | pass | exit 0, stdout "A😀\nA😀\n" | exit 0, stdout "A😀\nA😀\n" |
| compact | 8.6.18, 9.0.4, 9.1.0, 8.6.18 UCS-4 | pass | exit 0, stdout "A😀\nA😀\n" | exit 0, stdout "A😀\nA😀\n" |
| compact-isolated | 8.6.18, 9.0.4, 9.1.0, 8.6.18 UCS-4 | pass | exit 0, stdout "A😀\nA😀\n" | exit 0, stdout "A😀\nA😀\n" |
| minify | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "A😀\nA😀\n" | exit 0, stdout "WRONG\nWRONG\n" |
| compact | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "A😀\nA😀\n" | exit 0, stdout "WRONG\nWRONG\n" |
| compact-isolated | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "A😀\nA😀\n" | exit 0, stdout "WRONG\nWRONG\n" |

The table uses `LC_ALL=C.utf8` and matched dialect profiles for C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. It also includes C Tcl 8.6.18 with `TCL_UTF_MAX=6`, Jim 0.81 with UTF-8 enabled and Jim 0.84 with UTF-8 disabled. Error text is the first stderr line with script paths removed.

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/minify.rs#L2959)

The `adjacent-combining`, `adjacent-variation`, `adjacent-zwj` and `adjacent-skin` witnesses use the same source shape with U+0301, U+FE0F, U+200D followed by U+1F4BB, and U+1F3FD respectively.

2667
Formatter and minifier make a literal dollar before a Unicode glyph invalid on C Tcl
In C Tcl the unbraced dollar before a Japanese, Arabic, Hebrew, or emoji name can be literal. The default formatter and minifier emit a braced dollar followed by more text, which fails to parse. The original dollar is a variable prefix in Jim for these witnesses, and its matched rewrite controls pass.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

Save the original below as UTF-8 in `repro.tcl`. Execute the original and the generated file with the same interpreter, using the matching tool profile.

```sh
tcl format --dialect tcl8.6 repro.tcl > rewritten.tcl
tcl minify --dialect tcl8.6 repro.tcl > minified.tcl
LC_ALL=C.utf8 tclsh repro.tcl
LC_ALL=C.utf8 tclsh rewritten.tcl
```

Original UTF-8 source

```tcl
proc p {} {
 set 変数 local
 puts $変数
}
p
```

Actual format output under `tcl8.6`

```tcl
proc p {} {
    set 変数 local
    puts {$}変数
}

p
```

Actual default minifier output under `tcl8.6`

```tcl
proc p {} {set 変数 local;puts {$}変数};p
```

## Oracle results

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| format | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, 8.6.18 UCS-4 | mismatch | exit 0, stdout "$変数\n" | exit 1, stdout "", stderr "extra characters after close-brace" |
| minify | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, 8.6.18 UCS-4 | mismatch | exit 0, stdout "$変数\n" | exit 1, stdout "", stderr "extra characters after close-brace" |
| compact | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, 8.6.18 UCS-4 | mismatch | exit 0, stdout "$変数\n" | exit 1, stdout "", stderr "extra characters after close-brace" |
| format | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "local\n" | exit 0, stdout "local\n" |
| minify | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "local\n" | exit 0, stdout "local\n" |
| compact | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "local\n" | exit 0, stdout "local\n" |

The table uses `LC_ALL=C.utf8` and matched dialect profiles for C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. It also includes C Tcl 8.6.18 with `TCL_UTF_MAX=6`, Jim 0.81 with UTF-8 enabled and Jim 0.84 with UTF-8 disabled. Error text is the first stderr line with script paths removed.

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/formatting/engine.rs#L166)

With the same original in Jim, the bare spelling is a variable reference and succeeds with stdout `local`. The default Jim formatter and minifier preserve it. ASCII `puts $-` also exposes the literal-dollar case on C Tcl.

2668
Isolated minification renames a namespaced procedure without updating its qualified call
The isolated tier compacts a namespaced procedure declaration and leaves the qualified call at its old spelling in the same file. Japanese, Arabic, and emoji names reproduce. The ASCII qualified-call control also fails.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

Save the original below as UTF-8 in `repro.tcl`. Execute the original and the generated file with the same interpreter, using the matching tool profile.

```sh
tcl minify --dialect tcl8.6 --compact --isolated repro.tcl > rewritten.tcl
LC_ALL=C.utf8 tclsh repro.tcl
LC_ALL=C.utf8 tclsh rewritten.tcl
```

Original UTF-8 source

```tcl
namespace eval 日本語 {variable データ yes; proc 取得 {} {variable データ; return ${データ}}}
puts [日本語::取得]
```

Actual compact-isolated output under `tcl8.6`

```tcl
namespace eval 日本語 {variable データ yes;proc a {} {variable データ;return ${データ}}};puts [日本語::取得]
```

## Oracle results

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| minify | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "yes\n" | exit 0, stdout "yes\n" |
| compact | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "yes\n" | exit 0, stdout "yes\n" |
| compact-isolated | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "yes\n" | exit 1, stdout "", stderr "invalid command name \"日本語::取得\"" |
| aggressive | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "yes\n" | exit 0, stdout "yes\n" |

The table uses `LC_ALL=C.utf8` and matched dialect profiles for C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. It also includes C Tcl 8.6.18 with `TCL_UTF_MAX=6`, Jim 0.81 with UTF-8 enabled and Jim 0.84 with UTF-8 disabled. Error text is the first stderr line with script paths removed.

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/minify.rs#L1255)

The declaration and qualified call are in one file. This also reproduces with Arabic and emoji names and an ASCII qualified-name control. See [#1193](https://github.com/bitwisecook/tcl-lsp/issues/1193) for prior work on procedure identity.

2669
Aggressive minification folds braced variable writes while leaving stale reads
The aggressive tier folds successive writes to a short replacement variable and leaves a read using the old name. The Hebrew witness prints AB before editing and raises afterwards. Every sampled BLNS identifier changed behaviour in at least one valid configuration in the aggressive comparison, including with abbreviation disabled.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

Save the original below as UTF-8 in `repro.tcl`. Execute the original and the generated file with the same interpreter, using the matching tool profile.

```sh
tcl minify --dialect tcl8.6 --aggressive repro.tcl > rewritten.tcl
LC_ALL=C.utf8 tclsh repro.tcl
LC_ALL=C.utf8 tclsh rewritten.tcl
```

Original UTF-8 source

```tcl
proc p {} {
 set {משתנה} A
 append {משתנה} B
 puts ${משתנה}
}
p
```

Actual aggressive output under `tcl8.6`

```tcl
proc p {} {set a AB;puts ${משתנה}};p
```

## Oracle results

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| minify | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "AB\n" | exit 0, stdout "AB\n" |
| compact | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "AB\n" | exit 0, stdout "AB\n" |
| aggressive | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "AB\n" | exit 1, stdout "", stderr "can't read \"משתנה\": no such variable" |
| aggressive-no-abbrev | 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "AB\n" | exit 1, stdout "", stderr "can't read \"משתנה\": no such variable" |

The table uses `LC_ALL=C.utf8` and matched dialect profiles for C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. It also includes C Tcl 8.6.18 with `TCL_UTF_MAX=6`, Jim 0.81 with UTF-8 enabled and Jim 0.84 with UTF-8 disabled. Error text is the first stderr line with script paths removed.

## BLNS-derived corroborating witness

```sh
tcl minify --dialect tcl8.6 --aggressive repro.tcl > rewritten.tcl
```

Original UTF-8 source

```tcl
proc sample {} {
 set {v_🏳0🌈️_end} first
 append {v_🏳0🌈️_end} second
 puts ${v_🏳0🌈️_end}
}
sample
```

Actual aggressive output under `tcl8.6`

```tcl
proc sample {} {set a firstsecond;puts ${v_🏳0🌈️_end}};sample
```

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| aggressive | 8.4.20, 8.5.19 | mismatch | exit 0, stdout "firstsecond\n" | exit 1, stdout "", stderr "can't read \"v_ð^_^O³0ð^_^L^H️_end\": no such variable" |
| aggressive-no-abbrev | 8.4.20, 8.5.19 | mismatch | exit 0, stdout "firstsecond\n" | exit 1, stdout "", stderr "can't read \"v_ð^_^O³0ð^_^L^H️_end\": no such variable" |
| aggressive | 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "firstsecond\n" | exit 1, stdout "", stderr "can't read \"v_🏳0🌈️_end\": no such variable" |
| aggressive-no-abbrev | 8.6.18, 9.0.4, 9.1.0, Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "firstsecond\n" | exit 1, stdout "", stderr "can't read \"v_🏳0🌈️_end\": no such variable" |

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/minify.rs#L574)

This was also confirmed with an identifier derived from [Big List of Naughty Strings at `db33ec7b1d`](https://github.com/minimaxir/big-list-of-naughty-strings/tree/db33ec7b1d5d9616a88c76394b7d0897bd0b97eb). See the second witness. Ordinary compact minification passes both witnesses.

2670
Aggressive minification puts an adjacent emoji inside a generated alias name in Jim
With Jim, aggressive minification introduces an alias into a BLNS keycap string and appends the final emoji to the alias name inside a variable reference. The original succeeds and the rewrite reads an unset name. Disabling abbreviations preserves the failure.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

Save the original below as UTF-8 in `repro.tcl`. Execute the original and the generated file with the same interpreter, using the matching tool profile.

```sh
tcl minify --dialect jim --aggressive --no-abbreviations repro.tcl > rewritten.tcl
tcl minify --dialect jim --aggressive repro.tcl > abbreviated.tcl
LC_ALL=C.utf8 jimsh repro.tcl
LC_ALL=C.utf8 jimsh rewritten.tcl
```

Original UTF-8 source

```tcl
set literal {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟}
set quoted "0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟"
puts [list $literal $quoted [string length $literal]]
```

Actual aggressive-no-abbrev output under `jim`

```tcl
set a {️⃣ };set literal {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟};set quoted 0${a}1${a}2${a}3${a}4${a}5${a}6${a}7${a}8${a}9${a🔟};puts [list $literal $quoted [string length $literal]]
```

## Oracle results

| Mode | Interpreters | Comparison | Original | Rewritten |
| --- | --- | --- | --- | --- |
| minify | 8.4.20, 8.5.19 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} 44\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} 44\n" |
| aggressive | 8.4.20, 8.5.19 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} 44\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} 44\n" |
| aggressive-no-abbrev | 8.4.20, 8.5.19 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} 44\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ ð^_^T^_} 44\n" |
| minify | 8.6.18 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 42\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 42\n" |
| aggressive | 8.6.18 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 42\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 42\n" |
| aggressive-no-abbrev | 8.6.18 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 42\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 42\n" |
| minify | 9.0.4, 9.1.0, Jim 0.82, Jim 0.83, Jim 0.84, 8.6.18 UCS-4, Jim 0.81 UTF-8 enabled | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" |
| aggressive | 9.0.4, 9.1.0, 8.6.18 UCS-4 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" |
| aggressive-no-abbrev | 9.0.4, 9.1.0, 8.6.18 UCS-4 | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" |
| minify | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.84 UTF-8 disabled | pass | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 84\n" | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 84\n" |
| aggressive | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 84\n" | exit 1, stdout "", stderr "can't read \"a🔟\": no such variable" |
| aggressive-no-abbrev | Jim 0.76, Jim 0.77, Jim 0.78, Jim 0.79, Jim 0.80, Jim 0.81, Jim 0.84 UTF-8 disabled | mismatch | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 84\n" | exit 1, stdout "", stderr "can't read \"a🔟\": no such variable" |
| aggressive | Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled | mismatch | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" | exit 1, stdout "", stderr "can't read \"a🔟\": no such variable" |
| aggressive-no-abbrev | Jim 0.82, Jim 0.83, Jim 0.84, Jim 0.81 UTF-8 enabled | mismatch | exit 0, stdout "{0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} {0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟} 41\n" | exit 1, stdout "", stderr "can't read \"a🔟\": no such variable" |

The table uses `LC_ALL=C.utf8` and matched dialect profiles for C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. It also includes C Tcl 8.6.18 with `TCL_UTF_MAX=6`, Jim 0.81 with UTF-8 enabled and Jim 0.84 with UTF-8 disabled. Error text is the first stderr line with script paths removed.

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/minify.rs#L2170)

The text is the keycap sequence from [Big List of Naughty Strings at `db33ec7b1d`](https://github.com/minimaxir/big-list-of-naughty-strings/tree/db33ec7b1d5d9616a88c76394b7d0897bd0b97eb). The generated `${a🔟}` asks Jim to read a variable named `a🔟`, while the alias preamble only defines `a`. The existing standalone non-BLNS witness for removing original braces exercises a separate transformation.

2671
LSP Rename leaves a dangling brace in braced variable declarations
The edit removes the opening brace and leaves the closing brace, producing set renamed} first. Japanese, Arabic, Hebrew, emoji, and the ASCII control reproduced with the two tested LSP configurations. The edits were executed by each corresponding interpreter family.

Tested on [`rust` at `7806f2a886`](https://github.com/bitwisecook/tcl-lsp/commit/7806f2a886f99c14406e8b9504e5cebc65aa3e34).

## Reproduction

With LSP position encoding `utf-16`, call `textDocument/rename` with `newName: "renamed"` at the first character of `変数` in the final `${変数}` reference below. This is zero-based line 3, character 8. Apply the returned `WorkspaceEdit`, then run each file in the corresponding interpreter.

```tcl
proc p {} {
 set {変数} first
 append {変数} second
 puts ${変数}
}
p
```

The server returned these edits for the Japanese case. The first edit covers `{変` rather than the two characters of the name.

```json
[
  {
    "range": {
      "start": {
        "line": 1,
        "character": 5
      },
      "end": {
        "line": 1,
        "character": 8
      }
    },
    "newText": "renamed"
  },
  {
    "range": {
      "start": {
        "line": 2,
        "character": 8
      },
      "end": {
        "line": 2,
        "character": 12
      }
    },
    "newText": "renamed"
  },
  {
    "range": {
      "start": {
        "line": 3,
        "character": 6
      },
      "end": {
        "line": 3,
        "character": 11
      }
    },
    "newText": "${renamed}"
  }
]
```

Applied output

```tcl
proc p {} {
 set renamed} first
 append renamed second
 puts ${renamed}
}
p
```

The same operation on the ASCII control produced this file.

```tcl
proc p {} {
 set renamed} first
 append renamed second
 puts ${renamed}
}
p
```

## Oracle results

The five names (`変数`, `متغير`, `משתנה`, `v_😀_end`, and `longname`) print `firstsecond` before the edit and fail after it on C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.76, 0.77, 0.78, 0.79, 0.80, 0.81, 0.82, 0.83 and 0.84. The C Tcl edits came from the `tcl8.6` LSP profile and the Jim edits from the `jim` LSP profile. The Japanese edited script exits 1 with `wrong # args: should be "proc name args body"` on C Tcl 8.6.18. The intended renamed script should still print `firstsecond`.

[Relevant source at the tested revision](https://github.com/bitwisecook/tcl-lsp/blob/7806f2a886f99c14406e8b9504e5cebc65aa3e34/rust/tcl-lsp-core/src/rename.rs#L1382)
