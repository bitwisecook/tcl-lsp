proc p {q} {
    while {[llength $q]} {
        puts $x
        set x 1
        set q [lrange $q 1 end]
    }
    return $x
}
p {1 2}
