proc p {} {
    set i 1
    set arr($i) [list 1]
    set i 2
    puts $i[lsort [array names arr]]
}
p
