set ::seen 0
namespace eval ns {variable v 0; proc nv {} {variable v; return $v}}
proc a1 {} {return ${::seen}}
proc a2 {} {return "x$::seen"}
proc a3 {} {return [expr {$::seen + 1}]}
proc a4 {} {set y $::seen; return $y}
proc a5 {} {if {$::seen} {return 1}; return 0}
proc a6 {} {upvar #0 seen s; return $s}
proc a7 {} {return $::arr(k)}
proc a8 {} {set y [expr {$::seen * 2}]; return $y}
proc a9 {} {return [string length $::seen]}
proc a10 {} {set y 1; return $y}
proc a11 {} {return [set ::seen]}
proc a12 {} {set ::seen}
