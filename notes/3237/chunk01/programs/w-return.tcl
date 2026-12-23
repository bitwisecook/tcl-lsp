rename regexp match
proc p {} {
    set n 41
    set r [match b abc n]
    return $r$n
}
puts [p]
