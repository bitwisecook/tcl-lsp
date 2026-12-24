proc p {x} {
    set n 41
    if {$x} {puts $n}
    if {$x < 5} {set z [incr n]; puts $z}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
