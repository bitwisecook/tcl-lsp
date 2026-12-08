proc q {} {
    set arr(j) 1
    p
}
proc p {} {
    upvar 1 arr a
    set a(k) 1
    puts $a(j)
}
q
