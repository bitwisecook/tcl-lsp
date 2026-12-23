proc p {x} {
    set n 41
    if {$x} {puts $n}
    set y [expr {[incr n] + 1}]
    puts $y
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
