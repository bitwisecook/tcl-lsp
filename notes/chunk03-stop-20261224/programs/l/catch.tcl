proc p {x} {
    set n 41
    if {$x} {puts $n}
    catch {set y [incr n]; error x}
    puts $y
}
puts [catch {p 0} r]:$r
puts [catch {p 1} r]:$r
puts [catch {p 2} r]:$r
