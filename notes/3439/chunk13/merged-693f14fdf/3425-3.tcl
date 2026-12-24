proc p {} {
    try {set z 1} on ok {m o} {}
    puts $m
}
p
