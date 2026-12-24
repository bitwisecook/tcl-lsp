proc f {n d} {
    if {$n == 0} {return old}
    proc $d {n d} {return new$n}
    f [expr {$n-1}] $d
}
puts [f 3 f]
