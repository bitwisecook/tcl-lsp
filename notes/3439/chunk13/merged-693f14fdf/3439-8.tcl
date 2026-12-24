proc p {} {
    set i 1
    append arr($i) x
    set i 2
    puts $i[lsort [array names arr]]
}
p
