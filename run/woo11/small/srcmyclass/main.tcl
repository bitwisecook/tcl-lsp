oo::class create C {method m {} {myclass c 1}}
source [file join [file dirname [info script]] inc.tcl]
puts [[C new] m]
