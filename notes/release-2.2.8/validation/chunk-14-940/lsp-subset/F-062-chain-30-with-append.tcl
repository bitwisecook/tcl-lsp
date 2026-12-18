set ys {}
foreach i {1 2 3} {
    if {$i == 0} {lappend ys 0}
    if {$i == 1} {lappend ys 1}
    if {$i == 2} {lappend ys 2}
    if {$i == 3} {lappend ys 3}
    if {$i == 4} {lappend ys 4}
    if {$i == 5} {lappend ys 5}
    if {$i == 6} {lappend ys 6}
    if {$i == 7} {lappend ys 7}
    if {$i == 8} {lappend ys 8}
    if {$i == 9} {lappend ys 9}
    if {$i == 10} {lappend ys 10}
    if {$i == 11} {lappend ys 11}
    if {$i == 12} {lappend ys 12}
    if {$i == 13} {lappend ys 13}
    if {$i == 14} {lappend ys 14}
    if {$i == 15} {lappend ys 15}
    if {$i == 16} {lappend ys 16}
    if {$i == 17} {lappend ys 17}
    if {$i == 18} {lappend ys 18}
    if {$i == 19} {lappend ys 19}
    if {$i == 20} {lappend ys 20}
    if {$i == 21} {lappend ys 21}
    if {$i == 22} {lappend ys 22}
    if {$i == 23} {lappend ys 23}
    if {$i == 24} {lappend ys 24}
    if {$i == 25} {lappend ys 25}
    if {$i == 26} {lappend ys 26}
    if {$i == 27} {lappend ys 27}
    if {$i == 28} {lappend ys 28}
    if {$i == 29} {lappend ys 29; append ys x}
}
puts [string length $ys]
