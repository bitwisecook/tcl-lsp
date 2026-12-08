proc p {} {
    set a(k) 1
    unset a(k)
    puts $a(k)
}
p
