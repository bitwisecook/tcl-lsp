proc p {x} {
    set n 41
    puts a
    if {$x} {puts [eval {set n}]; puts $n}
}
p 1
p 0
