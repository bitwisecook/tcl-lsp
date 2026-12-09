proc p {q} {
    while {[llength $q]} {
        set x 1
        puts $x
        set q [lrange $q 1 end]
    }
    return $x
}
p {1 2}
