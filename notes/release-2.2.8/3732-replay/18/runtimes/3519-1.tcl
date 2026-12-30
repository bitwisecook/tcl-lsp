puts [dict map {k v} {a 1 b 2} {append k x; incr v}]
puts [catch {dict map {k v} {a 1} {unset k}} m]:$m
puts [dict map {k v} {a 1 b 2} {if {$k eq "b"} break; set v}]:
proc w {} {set d {a 1}
 dict with d {
  error x
 }}
catch w; puts $errorInfo
proc u {} {set d {a 1}
 dict update d a b {error y}}
catch u; puts $errorInfo
proc w2 {} {set d {a 1}; dict with d {set d "a b c"; error z}}; catch w2; puts $errorInfo
catch {dict filter {a 1} script {k v} {error q}}; puts $errorInfo
puts [catch {coroutine c apply {{} {dict filter {a 1} script {k v} {yield 1}}}} m]:$m
