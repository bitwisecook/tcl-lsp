proc p {x} {
    set n 41
    puts a
    if {$x} {puts $n; return "v[set n]"}
}
p 1
p 0
