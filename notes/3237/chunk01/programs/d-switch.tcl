rename incr plus
rename plus add
proc p {} {
    set n 41
    switch -glob a* {a* {add n}}
    puts $n
}
p
