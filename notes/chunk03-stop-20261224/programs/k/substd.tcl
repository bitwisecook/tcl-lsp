proc p {x} {
    set n 41
    puts a
    if {$x} {puts [subst {$n}]; puts $n}
}
p 1
p 0
