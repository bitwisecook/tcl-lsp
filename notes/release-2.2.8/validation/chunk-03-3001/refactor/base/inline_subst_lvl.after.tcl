proc f {a} {
    puts [subst {[info level]}]
}
proc g {} {
    puts [subst {[info level]}]
}
g
