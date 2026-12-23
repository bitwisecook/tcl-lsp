proc x {} {return RAN}
proc p {} {
set l {-code error zz}
set c [catch {eval return $l} e]
puts "$c <$e>"
}
p

