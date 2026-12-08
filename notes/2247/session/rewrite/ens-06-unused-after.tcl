proc p {} {
    set d {a 1}
    dict with d {set a 2}
    set unused 1
    return ok
}
puts [p]
