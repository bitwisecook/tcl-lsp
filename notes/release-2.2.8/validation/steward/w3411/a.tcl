proc p {} {
    foreach i {1 2 3} {set n $i; my_next $i; set n 9}
    puts $n
}
proc my_next {i} {if {$i == 2} {return -code break}}
p
