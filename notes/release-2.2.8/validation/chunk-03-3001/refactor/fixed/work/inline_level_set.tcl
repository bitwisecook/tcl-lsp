proc f {a} {
    set x [info level]; puts $x
}
proc g {} {
    f 1
}
g
