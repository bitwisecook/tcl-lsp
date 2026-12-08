proc peek {name} {upvar 1 $name v; return $v}
set read_only 4
if {[peek read_only] == 4} {puts seen}
