proc p {c} {
    foreach x {} {}
    if {$c} {set x 1}
    puts $x
}
p 0
