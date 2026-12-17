proc p {} {
    set a(k) 1
    eval {set a(j) 1}
    puts $a(j)
}
p
