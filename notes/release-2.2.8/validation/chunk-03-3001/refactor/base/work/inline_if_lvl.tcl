proc f {a} {
    puts [if 1 {info level}]
}
proc g {} {
    f 1
}
g
