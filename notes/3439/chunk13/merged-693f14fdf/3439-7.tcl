proc p {} {
    set i 1
    lappend arr($i) x
    set i 2
    puts $i[lsort [array names arr]]
}
p
