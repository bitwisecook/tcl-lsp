proc f {a} {
    puts [uplevel 1 {info level}]
}
proc g {} {
    f 1
}
g
