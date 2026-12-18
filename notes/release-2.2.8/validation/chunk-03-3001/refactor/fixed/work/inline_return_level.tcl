proc f {a} {
    return -level 0 [info level]
}
proc g {} {
    f 1
}
g
