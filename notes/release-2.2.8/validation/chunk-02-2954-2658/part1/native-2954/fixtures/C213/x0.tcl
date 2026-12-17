proc p {} {
    set a(k) 1
    puts "[eval {set a(j) 1}] $a(j)"
}
p
