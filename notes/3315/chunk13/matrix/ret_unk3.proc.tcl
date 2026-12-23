proc x {} {return RAN}
proc p {} {
set c [catch {return -errorcode {A B} -code error msg} e]
puts "$c <$e> $::errorCode"
}
p

