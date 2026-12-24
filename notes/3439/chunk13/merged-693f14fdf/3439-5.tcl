proc p {} {
    set i 1
    incr arr($i)
    set i 2
    puts $i[lsort [array names arr]]
}
p
