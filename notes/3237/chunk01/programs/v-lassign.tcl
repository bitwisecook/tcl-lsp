rename lassign zz
rename incr lassign
proc p {v} {
    set n 41
    puts [lassign $v 1]
}
p n
