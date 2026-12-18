proc p {c n} {
    set x {}
    foreach i {1 2 3} {
        if {$c} {lappend x $i} else {set x "s$n"}
    }
    puts $x
}
p 1 2
