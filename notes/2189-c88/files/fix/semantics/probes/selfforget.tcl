package unknown {}
package ifneeded sf 1.0 {source inner.tcl; package forget sf; source again.tcl; package provide sf 1.0}
set ::again 0
package require sf
puts [list sf [package files sf] [package files innerPkg]]
package ifneeded inner2 1.0 {source inner.tcl; package provide inner2 1.0}
package ifneeded outer2 1.0 {package require inner2; source again.tcl; package provide outer2 1.0}
package require outer2
puts [list outer2 [package files outer2] [package files inner2]]
package ifneeded enc 1.0 {source -encoding nosuchenc inner.tcl; package provide enc 1.0}
puts [list enc [catch {package require enc} r] $r [package files enc]]
