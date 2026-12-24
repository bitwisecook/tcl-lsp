proc p {x} {
    set n 41
    if {$x} {puts $n}
    for {set i [incr n]} {$i < 44} {incr i} {puts $i}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
