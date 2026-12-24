proc p {a b} {
    if {$a \
        && $b} {return yes}
    return no
}
puts [p 1 1]
