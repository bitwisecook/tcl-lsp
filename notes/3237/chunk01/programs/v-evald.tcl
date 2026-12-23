rename eval ev
proc p {v} {
    set n 41
    ev $v
    puts done
}
p {puts $n}
