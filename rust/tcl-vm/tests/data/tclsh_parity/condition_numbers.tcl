# Conditions that are nearly numbers: a bad octal, a list and a word that is no
# boolean (#3484, #3487).
foreach e {
 {if {"08"} {concat y} else {concat n}}
 {set x 09; expr {$x || 0}}
 {set x 09; if {$x} {concat y}}
 {set x 09; set q n; while {$x} {set q y; break}; set q}
 {set x 09; expr {$x && 0}}
 {set x 09; expr {$x ? 1 : 2}}
 {expr {!"08"}}
 {set x 08; expr {!$x}}
 {if {!"08"} {concat y}}
 {set m {1 + 0}; if {$m} {}}
 {set m {1 + 0}; expr {$m && 1}}
 {set m {a b}; expr {!$m}}
 {set a [list 1 2 3]; if {$a} {}}
} {
 catch {proc p {} $e}; puts "$e => [catch p m] $m"
}
