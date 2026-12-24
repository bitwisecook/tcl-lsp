proc get {v} {upvar 1 $v q; return $q}
proc p {x} {
    set n 41
    puts a
    if {$x} {puts [get n]; puts $n}
}
p 1
p 0
