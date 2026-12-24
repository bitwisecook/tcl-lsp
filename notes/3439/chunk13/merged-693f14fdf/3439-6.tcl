proc p {} {
    set i 1
    foreach arr($i) {0 1} {}
    set i 2
    puts $i[lsort [array names arr]]
}
p
