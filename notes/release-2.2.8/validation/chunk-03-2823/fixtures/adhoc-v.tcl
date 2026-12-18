proc p {s} {
 set start 0
 while {[regexp -start $start -- a $s]} {
  break
 }
}
p abc
