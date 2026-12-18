set out {}
foreach a {1 2} {
    foreach b {1 2} {
        foreach c {1 2} {
            if {$c == 1} {lappend out $c}
        }
        if {$b == 1} {lappend out $b}
    }
    if {$a == 1} {lappend out $a}
}
puts [llength $out]
