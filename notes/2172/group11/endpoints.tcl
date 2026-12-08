proc show {label body} {
    catch {uplevel #0 $body} m
    set lines [split $::errorInfo \n]
    puts "$label: [list $m] | [lrange $lines 1 3]"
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
show nested-ok-then-bad {set y [list a]"b}
show quote-in-bracket {set y [list "a]; puts hi}
show deep {set y [list [list "a]]}
show unterminated-trailing-space "set x \" "
show bracket-last {set y [}
show brace-last "set y $ob"
show brace-in-bracket "set y \[list ${ob}a\]; puts hi"
