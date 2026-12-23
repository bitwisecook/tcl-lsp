proc p {x} {
    set n 41
    puts a
    switch -glob -- $x 1* {puts $n} default {puts "n $n"}
}
p 1
p 0
