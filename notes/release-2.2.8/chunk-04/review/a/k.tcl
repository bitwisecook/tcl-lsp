### lm
proc p {} {
    set l abc
    return [lmap q $l {string length $q}]
}
puts [p]
### full
proc p {} {
    set l abc
    lmap q $l {puts $q}
    puts done
}
p
### af
proc p {} {
    set l {a b}; set n 2
    foreach x $l {puts $x$n}
    foreach {x y} $n {puts $x}
    puts $n
}
p
### incrfe
proc p {} {
    set n 2
    incr n
    foreach x $n {puts $x}
}
p
