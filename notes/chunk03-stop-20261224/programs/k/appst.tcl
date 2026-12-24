proc p {x} {
    set n 41
    puts a
    switch -glob -- $x 1* {puts $n; append n z; puts $n}
}
p 1
p 0
