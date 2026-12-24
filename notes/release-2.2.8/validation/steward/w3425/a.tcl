proc p n {try {set x $n} on ok r {puts $r}
return z}
puts [p 4]
