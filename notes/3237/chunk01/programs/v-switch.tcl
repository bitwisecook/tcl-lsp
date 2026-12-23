rename incr plus
proc p {v} {
    set n 41
    switch [plus $v] {42 {puts ok} default {puts bad}}
}
p n
