proc p {c} {
    set a(k) 1
    if {$c} {set a(j) 1}
    puts $a(j)
}
p 1
