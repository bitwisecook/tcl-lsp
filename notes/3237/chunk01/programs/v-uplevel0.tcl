rename uplevel up
proc p {v} {
    set n 41
    up 0 $v
    puts done
}
p {puts $n}
