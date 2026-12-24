proc x {} {return RAN}
set c [catch {return -errorcode {A B} -code error msg} e]
puts "$c <$e> $::errorCode"
