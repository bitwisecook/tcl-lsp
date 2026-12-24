proc p {x} {
    set n 41
    puts a
    switch -glob -- $x 1* {if {[info exists n]} {puts $n}}
}
p 1
p 0
