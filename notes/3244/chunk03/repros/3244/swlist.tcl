proc p {x} {
    set n 41
    puts a
    switch $x {1 {puts [set n]; puts $n}}
}
p 1
p 0
