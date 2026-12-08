proc t4 {} {
    set out {}
    foreach a {1 2 3} {
        if {$a == 1} continue
        set r [lmap b {x y} { if {$b eq "y"} { continue }; set b }]
        foreach {k v} {k1 v1 k2 v2} { if {$k eq "k2"} { foreach q {1 2} { lappend out $a$k$q } } else { lappend out $a$k$r } }
        if {$a == 3} break
    }
    return $out
}
t4
