proc p {} {
    set a(k) 1
    puts "[array set a {j 1}] $a(j)"
}
p
