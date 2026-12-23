proc p {x} {
    set n 41
    puts a
    if {$x} {foreach i {1} {if {$i} {puts [set n]}}; puts $n}
}
p 1
p 0
