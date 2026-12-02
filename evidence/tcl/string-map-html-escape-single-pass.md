# A literal `string map` HTML escape is single-pass and keeps CR and LF

## Question

Does `string map {& &amp; < &lt; > &gt; {"} &quot; ' &#39;}` remove every `<`, `>`, `"` and `'` and leave no `&` outside the five entities, without escaping the entities it inserts a second time? Does it leave CR and LF in place? Does a map that omits the quote characters leave them? On BIG-IP no built-in HTML encoder exists (the documented `HTML::` commands are `comment`, `disable`, `enable`, `tag` and `tag attribute`), so a literal `string map` is how a rule escapes HTML; these rows back the `html-escaped` row of design [393](../../docs/design/registry/model/393-taint.md#the-appliance-answers-for-irules-getters), and show that `html-escaped` does not imply `crlf-free`. The file does not measure the analyser, and does not show TMM's `string map`.

## Assumptions

Each row used a fresh process on 2026-12-02 UTC with the exact script below on standard input, no command-line arguments and `LC_ALL=C`. The `special` column is 1 when a raw `<`, `>`, `"` or `'` remains, `bare_amp` when an `&` remains after removing the five entities, `crlf` when a CR or LF remains. The Tcl rows are the session's reference `tclsh` builds; the Jim row is the pinned oracle built by `scripts/dev/ensure-jim-oracle.sh` at the revision in `rust/tcl-test-support/jim-reference.txt`. Other inherited environment details: Not recorded. BIG-IP was not run; iRules are taken to share Tcl 8.4's `string map`, which this file does not establish.

## Script

```tcl-visible
puts [list VERSION [info patchlevel]]
set map {& &amp; < &lt; > &gt; {"} &quot; ' &#39;}
foreach v [list {<a href="x" onclick='y'>} {&lt;} {&amp;&} "\r\n<b>" {} {plain}] {
    set e [string map $map $v]
    puts [list [string map [list \r \\r \n \\n] $v] -> [string map [list \r \\r \n \\n] $e] special [regexp {[<>"']} $e] bare_amp [expr {[string first & [string map {&amp; {} &lt; {} &gt; {} &quot; {} &#39; {}} $e]] >= 0}] crlf [regexp {[\r\n]} $e]]
}
set partial {< &lt; > &gt;}
puts [list PARTIAL_MAP [string map $partial {"x" onclick='y'}]]
```

## Results

### Tcl 8.4.20

- Launch argv: `tclsh8.4`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.4.20
{<a href="x" onclick='y'>} -> {&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;} special 0 bare_amp 0 crlf 0
{&lt;} -> {&amp;lt;} special 0 bare_amp 0 crlf 0
{&amp;&} -> {&amp;amp;&amp;} special 0 bare_amp 0 crlf 0
{\r\n<b>} -> {\r\n&lt;b&gt;} special 0 bare_amp 0 crlf 1
{} -> {} special 0 bare_amp 0 crlf 0
plain -> plain special 0 bare_amp 0 crlf 0
PARTIAL_MAP {"x" onclick='y'}
```

- Standard error: empty

### Tcl 8.5.19

- Launch argv: `tclsh8.5`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.5.19
{<a href="x" onclick='y'>} -> {&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;} special 0 bare_amp 0 crlf 0
{&lt;} -> {&amp;lt;} special 0 bare_amp 0 crlf 0
{&amp;&} -> {&amp;amp;&amp;} special 0 bare_amp 0 crlf 0
{\r\n<b>} -> {\r\n&lt;b&gt;} special 0 bare_amp 0 crlf 1
{} -> {} special 0 bare_amp 0 crlf 0
plain -> plain special 0 bare_amp 0 crlf 0
PARTIAL_MAP {"x" onclick='y'}
```

- Standard error: empty

### Tcl 8.6.18

- Launch argv: `tclsh8.6`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 8.6.18
{<a href="x" onclick='y'>} -> {&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;} special 0 bare_amp 0 crlf 0
{&lt;} -> {&amp;lt;} special 0 bare_amp 0 crlf 0
{&amp;&} -> {&amp;amp;&amp;} special 0 bare_amp 0 crlf 0
{\r\n<b>} -> {\r\n&lt;b&gt;} special 0 bare_amp 0 crlf 1
{} -> {} special 0 bare_amp 0 crlf 0
plain -> plain special 0 bare_amp 0 crlf 0
PARTIAL_MAP {"x" onclick='y'}
```

- Standard error: empty

### Tcl 9.0.4

- Launch argv: `tclsh9.0`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.0.4
{<a href="x" onclick='y'>} -> {&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;} special 0 bare_amp 0 crlf 0
{&lt;} -> {&amp;lt;} special 0 bare_amp 0 crlf 0
{&amp;&} -> {&amp;amp;&amp;} special 0 bare_amp 0 crlf 0
{\r\n<b>} -> {\r\n&lt;b&gt;} special 0 bare_amp 0 crlf 1
{} -> {} special 0 bare_amp 0 crlf 0
plain -> plain special 0 bare_amp 0 crlf 0
PARTIAL_MAP {"x" onclick='y'}
```

- Standard error: empty

### Tcl 9.1.0

- Launch argv: `tclsh9.1`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 9.1.0
{<a href="x" onclick='y'>} -> {&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;} special 0 bare_amp 0 crlf 0
{&lt;} -> {&amp;lt;} special 0 bare_amp 0 crlf 0
{&amp;&} -> {&amp;amp;&amp;} special 0 bare_amp 0 crlf 0
{\r\n<b>} -> {\r\n&lt;b&gt;} special 0 bare_amp 0 crlf 1
{} -> {} special 0 bare_amp 0 crlf 0
plain -> plain special 0 bare_amp 0 crlf 0
PARTIAL_MAP {"x" onclick='y'}
```

- Standard error: empty

### Jim 0.84-15-g2f8e155

- Launch argv: `jimsh`
- Input channel: standard input.
- Command-line arguments: none.
- Exit status: 0
- Standard output:

```text-visible
VERSION 0.84-15-g2f8e155
{<a href="x" onclick='y'>} -> {&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;} special 0 bare_amp 0 crlf 0
{&lt;} -> {&amp;lt;} special 0 bare_amp 0 crlf 0
{&amp;&} -> {&amp;amp;&amp;} special 0 bare_amp 0 crlf 0
{\r\n<b>} -> {\r\n&lt;b&gt;} special 0 bare_amp 0 crlf 1
{} -> {} special 0 bare_amp 0 crlf 0
plain -> plain special 0 bare_amp 0 crlf 0
PARTIAL_MAP {"x" onclick='y'}
```

- Standard error: empty
