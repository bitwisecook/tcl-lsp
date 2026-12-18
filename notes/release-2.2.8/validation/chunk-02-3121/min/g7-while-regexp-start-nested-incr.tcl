proc p {s} {
    set start 0
    while {[regexp -start $start {(a)} $s m g1]} {
        puts [list $g1 [incr n]]
        break
    }
}
p aaa
