proc p {x} {
    set n 41
    if {$x} {puts $n}
    if {[incr n] > 5} {puts big} else {puts small}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
