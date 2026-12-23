rename set put
interp alias {} set {} put
proc p {v} {
    set n 41
    puts [put $v]
}
p n
