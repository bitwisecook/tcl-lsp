set out {}
foreach a {1 2} {
    set mid {}
    foreach b {1 2} {
        set inner {}
        foreach c {1 2} {
            if {$c == 1} {lappend inner $c}
        }
        if {$b == 1} {lappend mid $inner}
    }
    if {$a == 1} {lappend out $mid}
}
puts [llength $out]
