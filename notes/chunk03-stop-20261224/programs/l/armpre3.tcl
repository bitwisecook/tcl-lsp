proc p {x} {
    set n 41
    if {$x} {catch {set y [info exists n]}; puts $y; puts $n}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
