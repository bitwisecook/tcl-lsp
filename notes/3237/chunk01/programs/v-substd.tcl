rename subst sb
proc p {v} {
    set n 41
    set r [sb "\$$v"]
    puts $r
}
p n
