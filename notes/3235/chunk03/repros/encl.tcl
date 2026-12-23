proc p {x} {
    foreach i {1} {set n 41; if {$x} {puts $n}}
    puts $n
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
