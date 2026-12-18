proc p {} {
    set a(k) 1
    unset a(k)
    puts "[eval {set a(k) 1}] $a(k)"
}
p
