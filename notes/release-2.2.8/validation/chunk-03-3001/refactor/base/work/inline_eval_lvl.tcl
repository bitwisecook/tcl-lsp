proc f {a} {
    puts [eval {info level}]
}
proc g {} {
    f 1
}
g
