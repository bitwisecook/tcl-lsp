proc f {n acc} {
    if {$n == 0} {return $acc}
    set c {set z [f 0 1]; set q [expr {[f 0 2] + 1}]}
    eval $c
    return [f [expr {$n - 1}] [expr {$acc + $z + $q}]]
}
puts [f 3 0]
