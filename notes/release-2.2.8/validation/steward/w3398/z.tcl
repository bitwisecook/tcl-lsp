proc f {} {
    array set d {1 a 2 b}
    set k 0
    if {$d([incr k]) eq "a"} {puts yes} else {puts no}
}
f
