proc p {x} {
    set n 41
    if {$x} {puts $n}
    switch [incr n] 42 {puts yes} default {puts no}
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
