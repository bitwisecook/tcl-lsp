# From 8.6 a compiled condition jumps on the operand of its `!`, so the message is
# the one of a condition (`TclOptimizeBytecode`, #3487).
foreach e {
 {set x 08; if {!$x} {concat y}}
 {set a abc; if {!$a} {}}
 {set a abc; if {!$a && 0} {}}
 {set a abc; while {!$a} {}}
 {set a abc; expr {!$a}}
 {set a abc; expr {!$a && 1}}
 {set a abc; expr {!$a ? 1 : 2}}
 {set a abc; expr {!!$a}}
 {set a abc; if {!!$a} {}}
 {set a {}; if {!$a} {}}
 {set a {a b c}; if {!$a} {}}
 {set a 1.5x; if {!$a} {}}
 {set a [list 1 2 3]; if {!$a} {}}
} {
 catch {proc p {} $e}; puts "$e => [catch p m] $m"
}
