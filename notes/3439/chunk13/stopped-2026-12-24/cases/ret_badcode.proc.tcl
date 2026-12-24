proc x {} {return RAN}
proc p {} {
set c [catch {return -code bogus x} e]
puts "$c <$e>"
set c [catch {return -level -1 x} e]
puts "$c <$e>"
}
p

