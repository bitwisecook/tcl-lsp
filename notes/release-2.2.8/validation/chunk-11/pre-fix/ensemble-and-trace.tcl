catch {array zz a} m; puts "zz [list $m] [list $::errorCode]"
catch {array n a} m; puts "n [list $m] [list $::errorCode]"
catch {string zz a} m; puts "strzz [list $m] [list $::errorCode]"
array set d {x 1}
proc tr {args} { lappend ::log $args }
trace add variable d unset tr
set log {}
unset d(x)
puts "nosearch-log=$log"
