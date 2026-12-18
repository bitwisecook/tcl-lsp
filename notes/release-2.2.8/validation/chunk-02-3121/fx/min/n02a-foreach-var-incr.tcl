proc p {l} {
    foreach a $l {
        puts [list $a [incr n]]
    }
}
p {x y}
