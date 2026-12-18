proc p {} {
    foreach key {a b} {
        puts [incr cnt($key)]
    }
}
p
