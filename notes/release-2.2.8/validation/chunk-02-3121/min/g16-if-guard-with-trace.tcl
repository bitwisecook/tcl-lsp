proc regexDemo {s} {
    if {[regexp {(a)} $s m g1]} {
        puts $g1
    }
}
trace add variable ::calls write ::cb
