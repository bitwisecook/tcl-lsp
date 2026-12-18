namespace eval a {}
proc p {} {set a:::b 3; set a::::b 4; puts [list $a:::b $a::::b [expr {$a:::b + 1}] [expr {$a::::b + 1}]]}; p
