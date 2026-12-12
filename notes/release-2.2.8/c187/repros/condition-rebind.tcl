proc ::tcl::mathfunc::poke {} {
    rename ::expr ::old_expr
    proc ::expr {args} {return expr-rebound}
    return 0
}
if {poke()} {}
set a -2
puts [expr {abs($a)}]
