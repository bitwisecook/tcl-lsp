if {[package vcompare [info tclversion] 9.0] < 0} {puts legacy; return}
upvar 0 a(k) untouched
set before [catch {set untouched(child) premature} beforeMessage]
upvar 0 b(k) promoted
array default set promoted fallback
set after [catch {set promoted(child) written} afterMessage]
puts [list $before $beforeMessage $after $afterMessage]
