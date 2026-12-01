# Glob brackets have no negation in `string match`

## Question

Does `string match` treat `[!…]` or `[^…]` as a negated character class, as shell globs and regular expressions do, or as a class that includes `!` or `^`? A validator written as `string match {/[!/\\]*} $u` to accept only same-origin paths would otherwise accept exactly the values it means to refuse. This backs the `redirect` sink and validator rules of design [393](../../docs/design/registry/model/393-taint.md#the-appliance-answers-for-irules-getters), which must use an anchored regular expression; the anchored `regexp` column is the form the design adopts. The file does not measure the analyser.

## Assumptions

Each row used a fresh process on 2026-12-01 UTC with the exact script below on standard input, no command-line arguments and `LC_ALL=C`. The Tcl rows are the session's reference `tclsh` builds; the Jim row is the pinned oracle built by `scripts/dev/ensure-jim-oracle.sh` at the revision in `rust/tcl-test-support/jim-reference.txt`. Other inherited environment details: Not recorded. BIG-IP was not run: whether TMM's `string match` and `matches_glob` behave the same is not shown here.

## Script

```tcl-visible
puts [list VERSION [info patchlevel]]
foreach u [list /a //evil "/\\evil" / !x ^x] {
    puts [list [list $u] bang [string match {/[!/\\]*} $u] caret [string match {/[^/\\]*} $u] lead-bang [string match {[!/]*} $u] regexp [regexp {^/(?:[^/\\]|$)} $u]]
}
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
/a bang 0 caret 0 lead-bang 1 regexp 1
//evil bang 1 caret 1 lead-bang 1 regexp 0
{{/\evil}} bang 1 caret 1 lead-bang 1 regexp 0
/ bang 0 caret 0 lead-bang 1 regexp 1
!x bang 0 caret 0 lead-bang 1 regexp 0
^x bang 0 caret 0 lead-bang 0 regexp 0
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
/a bang 0 caret 0 lead-bang 1 regexp 1
//evil bang 1 caret 1 lead-bang 1 regexp 0
{{/\evil}} bang 1 caret 1 lead-bang 1 regexp 0
/ bang 0 caret 0 lead-bang 1 regexp 1
!x bang 0 caret 0 lead-bang 1 regexp 0
^x bang 0 caret 0 lead-bang 0 regexp 0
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
/a bang 0 caret 0 lead-bang 1 regexp 1
//evil bang 1 caret 1 lead-bang 1 regexp 0
{{/\evil}} bang 1 caret 1 lead-bang 1 regexp 0
/ bang 0 caret 0 lead-bang 1 regexp 1
!x bang 0 caret 0 lead-bang 1 regexp 0
^x bang 0 caret 0 lead-bang 0 regexp 0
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
/a bang 0 caret 0 lead-bang 1 regexp 1
//evil bang 1 caret 1 lead-bang 1 regexp 0
{{/\evil}} bang 1 caret 1 lead-bang 1 regexp 0
/ bang 0 caret 0 lead-bang 1 regexp 1
!x bang 0 caret 0 lead-bang 1 regexp 0
^x bang 0 caret 0 lead-bang 0 regexp 0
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
/a bang 0 caret 0 lead-bang 1 regexp 1
//evil bang 1 caret 1 lead-bang 1 regexp 0
{{/\evil}} bang 1 caret 1 lead-bang 1 regexp 0
/ bang 0 caret 0 lead-bang 1 regexp 1
!x bang 0 caret 0 lead-bang 1 regexp 0
^x bang 0 caret 0 lead-bang 0 regexp 0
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
/a bang 0 caret 0 lead-bang 1 regexp 1
//evil bang 1 caret 1 lead-bang 1 regexp 0
{{/\evil}} bang 1 caret 1 lead-bang 1 regexp 0
/ bang 0 caret 0 lead-bang 1 regexp 1
!x bang 0 caret 0 lead-bang 1 regexp 0
^x bang 0 caret 0 lead-bang 0 regexp 0
```

- Standard error: empty
