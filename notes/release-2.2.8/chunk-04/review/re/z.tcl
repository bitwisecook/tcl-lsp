proc g x {return $x}
proc f {p} {
    if {$p <= 0} {return $p}
    set p 7
    return [g [expr {$p-1}]]
}
