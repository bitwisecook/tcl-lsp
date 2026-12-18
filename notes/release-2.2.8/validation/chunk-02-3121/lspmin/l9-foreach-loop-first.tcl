proc p {} {
    foreach it {1 2} {
        puts [incr a($k)]
        set k 1
    }
}
p
