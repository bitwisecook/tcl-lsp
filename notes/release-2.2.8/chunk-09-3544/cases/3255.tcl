proc p {} {
    switch -- a a {set z 1} default {set z 2}
    return $z
}
puts [p]
