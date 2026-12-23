rename subst sb
proc p {v} {
    set n 41
    puts [sb "\$$v"]
}
p n
