proc f {a} {
    puts [expr {[uplevel 1 {info level}]}]
}
proc g {} {
    f 1
}
g
