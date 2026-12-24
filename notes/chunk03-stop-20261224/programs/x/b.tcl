rename set S
rename append set
proc p {} {
    S n 41
    S m 1
    S o 2
    set n 5
    set m 6
    set o x
    return $n,$m,$o
}
puts [p]
