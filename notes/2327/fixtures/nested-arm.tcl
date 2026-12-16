proc p {c d} {
    set v2 0
    if {!$c} {
        puts a
    } else {
        set v2 2
        if {$d} {
            incr v2
            puts $v2
        }
    }
}
foreach c {0 1} {foreach d {0 1} {p $c $d}}
