proc x {} {return RAN}
proc p {} {
set x hi; set k error
set c [catch {return -code $k $x} e]
puts "$c <$e>"
}
p

