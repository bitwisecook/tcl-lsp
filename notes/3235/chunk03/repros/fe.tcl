proc p {x} {
    set n 41
    if {$x} {puts $n}
    foreach i [list [incr n] 2] {puts $i}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
