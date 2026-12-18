proc f {a} {
    set a [expr {[info level] * 2}]; puts $a
}
proc g {} {
    f 1
}
g
