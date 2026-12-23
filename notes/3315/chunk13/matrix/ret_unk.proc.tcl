proc x {} {return RAN}
proc p {} {
set x hi
set c [catch {return -foo bar $x} e]
puts "$c <$e>"
set c [catch {return a b} e]
puts "$c <$e>"
}
p

