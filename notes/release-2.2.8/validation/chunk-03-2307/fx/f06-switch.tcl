proc p {x} {
    set r 0
    switch $x { a { set r 1 } b { incr r 7 } default { set r dflt } }
}
foreach v {a b c} { puts [p $v] }
proc q {x} {
    set r 0
    switch -regexp -- $x { {^a} - {^b} { set r ab } {^c} { set r c; incr r } default { set r zz } }
}
foreach v {apple bat cat dog} { puts [q $v] }
