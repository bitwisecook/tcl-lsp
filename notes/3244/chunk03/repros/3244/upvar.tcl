proc p {x} {
    set n 41
    puts a
    if {$x} {upvar 0 n k; puts $k; puts $n}
}
p 1
p 0
