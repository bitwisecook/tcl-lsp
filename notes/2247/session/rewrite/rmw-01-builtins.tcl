proc p {} {
    set x 1
    incr x
    set l {}
    lappend l a b
    set s ab
    append s cd
    set dd {}
    dict set dd k v
    dict lappend dd k w
    return [list $x $l $s $dd]
}
puts [p]
