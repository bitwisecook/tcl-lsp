proc f {a} {
    puts "[info level]"
}
proc g {} {
    f 1
}
g
