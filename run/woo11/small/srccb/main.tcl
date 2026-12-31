oo::class create C {method m {} {{*}[callback h 1]}}
source [file join [file dirname [info script]] inc.tcl]
puts [[C new] m]
