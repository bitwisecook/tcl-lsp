proc p {x} {
    set n 41
    puts a
    if {$x} {puts [info exists n]; puts $n}
}
p 1
p 0
