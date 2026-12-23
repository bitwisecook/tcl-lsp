proc p {x} {
    set n 41
    if {$x} {puts $n}
    while {[incr n] < 44} {puts loop}
    puts [info exists n]
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
