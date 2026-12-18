proc p {} {
    set k 1
    unset k
    return [set a($k) 1]
}
p
