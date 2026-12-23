proc p {x} {
    set n 41
    puts a
    if {$x} {eval {puts [set n]}; puts $n}
}
p 1
p 0
