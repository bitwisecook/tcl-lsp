proc barePrefix {} {return a\101}
proc escapedMarkers {} {return "\044x\133error\135"}
proc mixedVar {} {set x B; return "\101$x"}
proc branch {} {if 1 {return \101}; return fallback}
proc optionCode {} {return -code ok \101}
proc catchOptions {} {catch {return -code ok \101} r; return $r}
puts [list [barePrefix] [escapedMarkers] [mixedVar] [branch] [optionCode] [catchOptions]]
