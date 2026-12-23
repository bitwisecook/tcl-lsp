proc p {x} {
    set n 41
    puts a
    if {$x} {puts [expr {[set n]+1}]; puts $n}
}
p 1
p 0
