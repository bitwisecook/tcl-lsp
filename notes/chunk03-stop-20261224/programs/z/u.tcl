proc p {} {
    set x 3
    set c {catch {puts $x; error a}; catch {set x 7}; puts $x}
    eval $c
    eval $c
    return $x
}
puts [p]
