proc g {} {
    set x 1
    set x [info level]; puts $x
    puts $x
}
g
