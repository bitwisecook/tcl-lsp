proc p c {if {$c} {set x 0x10} else {set x 0x20}
set y [expr {$x}]
puts $y}
p 1
p 0


# -------------
# optimised: 1 rewrite(s)
# O110  Simplify expression (instcombine)
