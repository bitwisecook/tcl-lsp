proc p {x} {
    set n 41
    puts a
    switch -glob -- $x 1* {puts $n; incr n; puts $n}
}
p 1
p 0
