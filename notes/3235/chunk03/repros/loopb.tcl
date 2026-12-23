proc p {x} {
    set n 1
    foreach i {1 2 3} {set y [incr n]; puts $y; set n 41; if {$x} {puts $n}}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
