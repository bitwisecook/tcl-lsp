proc p {x} {
    set n 41
    switch $x 1 {puts $n} default {set y [incr n]; puts $y}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
