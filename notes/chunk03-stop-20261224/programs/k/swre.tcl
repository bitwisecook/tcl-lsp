proc p {x} {
    set n 41
    puts a
    switch -regexp -- $x 1 {puts [set n]; puts $n}
}
p 1
p 0
