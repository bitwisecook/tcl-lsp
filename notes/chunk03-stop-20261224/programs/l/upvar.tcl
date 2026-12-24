proc p {x} {
    set n 41
    if {$x} {puts $n}
    set y [uplevel 0 {set n}]
    puts $y
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
