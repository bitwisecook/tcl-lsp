proc escaped {} {return \101}
proc generated {} {set x {\101}; return $x}
proc redirected {} {set x "\\101"; return $x}
proc expr_value {} {return [expr {1+2}]}
proc branch {choose} {if {$choose} {return \101}; return \102}
puts [list [escaped] [generated] [redirected] [expr_value] [branch 1] [branch 0]]
