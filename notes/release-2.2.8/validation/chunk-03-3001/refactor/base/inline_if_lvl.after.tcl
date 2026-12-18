proc f {a} {
    puts [if 1 {info level}]
}
proc g {} {
    puts [if 1 {info level}]
}
g
