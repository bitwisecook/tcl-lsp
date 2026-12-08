proc p {} {
    array set a {j 1}
    set a(k) 1
    puts $a(j)
}
p
