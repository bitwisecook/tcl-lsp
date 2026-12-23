proc x {} {return RAN}
proc p {} {
set x hi
set c [catch {return "a $x\n[list 1 2]"} e]
puts "$c <$e>"
}
p

