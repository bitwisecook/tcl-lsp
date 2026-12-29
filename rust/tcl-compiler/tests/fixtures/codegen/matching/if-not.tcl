proc negated {a b} {
    if {!$a} { return 1 }
    if {!$a && !$b} { return 2 }
    while {!$b} { incr b }
    expr {!$a}
}
