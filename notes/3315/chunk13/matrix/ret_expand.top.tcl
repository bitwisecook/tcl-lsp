proc x {} {return RAN}
set l {-code error zz}
set c [catch {eval return $l} e]
puts "$c <$e>"
