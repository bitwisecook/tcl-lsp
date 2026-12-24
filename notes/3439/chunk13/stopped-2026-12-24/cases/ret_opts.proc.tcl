proc x {} {return RAN}
proc p {} {
set x hi
set c [catch {return -code error $x} e o]
puts "$c <$e> $o"
}
p

