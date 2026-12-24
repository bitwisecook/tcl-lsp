# The frame a parse error logs for the command that failed to parse: 8.6 and
# later quote it through the construct that failed (C's `parsePtr->term`),
# however deeply nested; 8.4 and 8.5 quote the rest of the script, one byte
# less where that construct is its last byte. Each script runs a clean
# command first, so the malformed one is a deferred tail.
proc info_of {label script} {
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code [list $m] | [string map [list \n { | }] $::errorInfo]"
}
set ob \173
set cb \175
info_of extra-quote-more {set p 1; set y "a"b; puts hi}
info_of extra-quote-nl "set p 1; set y \"a\"b\nputs hi"
info_of extra-brace-more "set p 1; set y ${ob}a${cb}b; puts hi"
info_of extra-brace-last "set p 1; set y ${ob}a${cb}b"
info_of var-brace "set p 1; set y \$${ob}abc"
info_of var-brace-more "set p 1; set y \$${ob}abc\nputs hi"
info_of array-paren {set p 1; set y $a(b}
info_of array-paren-more "set p 1; set y \$a(b\nputs hi"
info_of quote-in-bracket {set p 1; set y [list "a]; puts hi}
info_of deep {set p 1; set y [list [list "a]]}
info_of trailing-space "set p 1; set x \" "
info_of bracket-last {set p 1; set y [}
info_of brace-last "set p 1; set y $ob"
info_of brace-in-bracket "set p 1; set y \[list ${ob}a\]; puts hi"
info_of idx-quote {set p 1; set y $a([set q "x)}
info_of idx-bracket-inner "set p 1; set y \$a(\[list ${ob}a${cb}b\])"
info_of bracket-inner-brace "set p 1; list \[set y ${ob}a${cb}b\]"
info_of bracket-inner-quote {set p 1; list [set y "a"b]}
info_of quote-then-bracket {set p 1; puts "[foo"}
info_of var-in-quote "set p 1; puts \"x\$${ob}abc\""
info_of welded-expand "set p 1; list ${ob}a${cb}${ob}*${cb}\$b"
info_of bracket-chain {set p 1; set y [a [b] [c}
info_of bracket-then-brace "set p 1; set y \[a \[b\] ${ob}c"
info_of second-line "set p 1; set a 1\nset y \[list \"a\]\nputs after"
info_of quote-term-last "set p 1; set y \[list \""
info_of idx-paren-in-bracket {set p 1; set y [list $a(b]}
info_of var-brace-in-bracket "set p 1; set y \[list \$${ob}ab\]; puts hi"
info_of bracket-in-quote-in-bracket {set p 1; set y [list "a[b"]}
info_of long-tail "set p 1; set y \[list \"[string repeat x 200]"
info_of eval-body {eval {set a 1; set x "}}
proc body-quote {} {set a 1; set x "}
info_of proc-body body-quote
proc body-nested {} "set a 1\nset y \[list \[list \"a\]\]"
info_of proc-nested body-nested
set c catch
puts "dynamic-catch: [$c {set a 1; set x "} m] [list $m] | [string map [list \n { | }] $::errorInfo]"
