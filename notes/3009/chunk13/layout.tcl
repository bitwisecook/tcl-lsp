proc c126_while {x} {while {$x} {}}
proc c127_empty {x} {for {} {$x} {} {}}
proc c127_whitespace {x} {for {} {$x} { 	
} {}}
proc c127_comment {x} {for {} {$x} {# leave x alone
} {}}
proc c127_semicolon {x} {for {} {$x} {;} {}}
proc c127_vtab {x} {for {} {$x} {} {}}
proc c127_nbsp {x} {for {} {$x} { } {}}
proc c127_real {x} {for {} {$x} {set x 0} {}}
proc c131_compact {x} {set a 1; lappend q [expr {$x*2}]}
proc c131_invoke {x} {set a 1; lappend q [identity [expr {$x*2}]]}
proc c131_expr_stk {script} {set a 1; lappend q [expr $script]}
proc identity {x} {return $x}
