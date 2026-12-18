proc p {} {
    puts [incr a($k)]
    set k 1
}
p
