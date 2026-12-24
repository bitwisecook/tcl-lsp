proc p {x} {
    foreach i {1} {set n 41; if {$x} {puts $n}}
    set y [incr n]
    puts $y
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
