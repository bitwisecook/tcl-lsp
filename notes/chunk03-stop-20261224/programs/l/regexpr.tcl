proc p {x} {
    set n 41
    if {$x} {puts $n}
    set y [regexp {q} abc n]
    puts $n
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
