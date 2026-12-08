proc show {label body} {
    set ::errorInfo {}
    set code [catch {uplevel #0 $body} m]
    set lines [split $::errorInfo \n]
    puts "$label: $code [list $m] | [lrange $lines 1 3]"
}
set ob \173
set cb \175
show extra-quote-more {set y "a"b; puts hi}
show extra-quote-nl "set y \"a\"b\nputs hi"
show extra-brace-more "set y ${ob}a${cb}b; puts hi"
show extra-brace-last "set y ${ob}a${cb}b"
show var-brace "set y \$${ob}abc"
show var-brace-more "set y \$${ob}abc\nputs hi"
show array-paren {set y $a(b}
show array-paren-more "set y \$a(b\nputs hi"
show quote-in-bracket {set y [list "a]; puts hi}
show deep {set y [list [list "a]]}
show trailing-space "set x \" "
show bracket-last {set y [}
show brace-last "set y $ob"
show brace-in-bracket "set y \[list ${ob}a\]; puts hi"
show idx-quote {set y $a([set q "x)}
show idx-bracket-inner "set y \$a(\[list ${ob}a${cb}b\])"
show bracket-inner-brace "list \[set y ${ob}a${cb}b\]"
show bracket-inner-quote {list [set y "a"b]}
show quote-then-bracket {puts "[foo"}
show var-in-quote "puts \"x\$${ob}abc\""
show welded-expand "list ${ob}a${cb}${ob}*${cb}\$b"
show bracket-chain {set y [a [b] [c}
show bracket-then-brace "set y \[a \[b\] ${ob}c"
show second-line "set a 1\nset y \[list \"a\]"
show quote-term-last "set y \[list \""
show idx-paren-in-bracket {set y [list $a(b]}
show var-brace-in-bracket "set y \[list \$${ob}ab\]; puts hi"
show bracket-in-quote-in-bracket {set y [list "a[b"]}
