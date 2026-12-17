proc setit {n val} {uplevel 1 [list set $n $val]}
set g 1
setit g 5
puts $g
