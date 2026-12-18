proc p {} {
    set k 1
    unset k
    return [set a([expr {$k+1}]) 1]
}
p
