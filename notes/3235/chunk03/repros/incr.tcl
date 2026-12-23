proc p {x} {
    set n 41
    if {$x} {puts $n}
    set m 0
    incr m [incr n]
    puts $m
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
