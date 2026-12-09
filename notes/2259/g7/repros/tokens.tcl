namespace eval ::mypkg { variable version 1 }
proc p {v} { namespace upvar ::mypkg $v local; return $local }
proc q {} { namespace upvar ::mypkg version local; upvar #0 ::mypkg::version a other b; return $local$a$b }
