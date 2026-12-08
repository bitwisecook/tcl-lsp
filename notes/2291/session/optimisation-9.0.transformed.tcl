proc escaped {} {return \101}
proc generated {} {set x {\101}; return {\101}}
proc redirected {} {set x "\\101"; return {\101}}
proc expr_value {} {return 3}
proc branch {choose} {if {$choose} {return \101}; return \102}
puts [list [escaped] [generated] [redirected] [expr_value] [branch 1] [branch 0]]
