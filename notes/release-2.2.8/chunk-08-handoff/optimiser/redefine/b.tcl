proc f {n} {
    set d f
    if {$n == 0} {return old}
    proc $d {n} {return new$n}
    f [expr {$n-1}]
}
puts [f 3]
