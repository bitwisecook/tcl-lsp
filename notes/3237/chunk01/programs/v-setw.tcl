rename set put
interp alias {} set {} put
proc p {v} {
    set n 41
    puts [put $v 5]
    puts $n
}
p n
