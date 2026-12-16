# after scripts finishing with return/break/continue/custom codes are background errors in C
proc bgerror m { puts [list legacy $m] }
after 0 {return -code error ret-err}
after 0 {return -code break}
after 0 {return -code 5}
after 0 {break}
after 0 {continue}
after 0 {error plain}
update
puts done
