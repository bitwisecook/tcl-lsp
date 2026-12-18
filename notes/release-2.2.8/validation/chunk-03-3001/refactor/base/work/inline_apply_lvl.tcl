proc f {a} {
    puts [apply {{} {info level}}]
}
proc g {} {
    f 1
}
g
