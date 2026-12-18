proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
set calls 0
trace add variable calls write {apply {args {}}}
regexDemo aaa
