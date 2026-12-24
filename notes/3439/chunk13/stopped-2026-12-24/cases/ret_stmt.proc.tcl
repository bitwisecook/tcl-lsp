proc x {} {return RAN}
proc p {} {
set x hi
catch {return $x} e
puts "<$e>"
}
p

