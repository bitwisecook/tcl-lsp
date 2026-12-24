proc p {} {
    set n 41
    puts [try {error a} on error n {list 3}]
    puts $n
}
p
