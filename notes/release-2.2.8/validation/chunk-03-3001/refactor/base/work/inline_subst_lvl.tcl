proc f {a} {
    puts [subst {[info level]}]
}
proc g {} {
    f 1
}
g
