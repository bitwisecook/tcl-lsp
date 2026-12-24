proc f {n} {
    if {$n == 0} {return done}
    set d f
    proc $d {n} {return new$n}
    return [f [expr {$n-1}]]
}
puts [f 3]
