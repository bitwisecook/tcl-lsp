proc p {x} {
    set n 41
    puts a
    if {$x} {time {puts [set n]} 1; puts $n}
}
p 1
p 0
