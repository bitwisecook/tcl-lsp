set a(j) 1
proc p {} {
    global a
    set a(k) 1
    puts $a(j)
}
p
