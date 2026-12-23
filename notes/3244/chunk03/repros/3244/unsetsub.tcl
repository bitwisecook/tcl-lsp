proc p {x} {
    set n 41
    puts a
    if {$x} {puts $n; puts [catch {unset n}]}
}
p 1
p 0
