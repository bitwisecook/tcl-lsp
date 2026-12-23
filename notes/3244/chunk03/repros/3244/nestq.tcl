proc p {x} {
    set n 41
    puts a
    if {$x} {puts [list a [list b [set n]]]; puts $n}
}
p 1
p 0
