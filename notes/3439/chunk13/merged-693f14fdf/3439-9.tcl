proc p {} {
    set i 1
    set arr($i) 1
    incr i
    puts $i[array names arr]
}
p
