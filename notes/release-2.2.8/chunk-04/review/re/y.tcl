proc g x {return $x}
proc a {p} {
    set p 7
    return [g [expr {$p-1}]]
}
proc b {p} {
    set p 7
    return [g $p]
}
proc c {p} {
    if {$p <= 0} {return $p}
    set p 7
    puts [g [expr {$p-1}]]
}
proc d {q} {
    if {$q <= 0} {return $q}
    set p 7
    return [g [expr {$p-1}]]
}
puts [a 3][b 3][d 3]
c 3
