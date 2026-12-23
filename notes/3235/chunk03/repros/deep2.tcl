proc p {x} {
    set n 41
    if {$x} {if {$x == 1} {puts $n} else {set y [set n]; puts $y}}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
