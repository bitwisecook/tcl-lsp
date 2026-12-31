oo::class create C {method m {{z 1}} {return $z}}
proc get {} {if {![info exists ::inst]} {set ::inst [C new]}; return $::inst}
puts [[get] m][[get] m 3]
