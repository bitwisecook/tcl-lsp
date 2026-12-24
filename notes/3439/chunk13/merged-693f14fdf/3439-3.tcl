proc p {} {
    set i 1
    set arr($i) [clock seconds]
    set i 2
    puts $i[lsort [array names arr]]
}
p
