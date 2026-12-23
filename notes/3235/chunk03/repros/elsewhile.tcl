proc p {x} {
    set n 41
    if {$x} {puts $n} else {while {[incr n] < 44} {puts loop}}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
