proc p {} {
	set fail false
	set already_applied false
	set hunknr 1
	foreach h {a b} {incr hunknr}
	if {!$fail} {puts $hunknr}
}
p
