interp alias {} get2 {} set
proc p {x} {
    set n 41
    puts a
    if {$x} {puts [get2 n]; puts $n}
}
p 1
p 0
