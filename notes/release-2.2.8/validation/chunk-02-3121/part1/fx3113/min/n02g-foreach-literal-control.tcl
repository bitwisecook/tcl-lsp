proc p {} {
    foreach a {x y} {
        puts [list $a [incr n]]
    }
}
p
