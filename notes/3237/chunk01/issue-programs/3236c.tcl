rename regexp rx
proc p {} {
    set n 41
    puts [rx {b+} abbc n]
    puts $n
}
p
