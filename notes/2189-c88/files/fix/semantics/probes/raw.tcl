package unknown {}
set dir lib
source [file join $dir index.tcl]
package require idxPkg
puts [package files idxPkg]
package ifneeded rel 1.0 {source ./inner.tcl; source [file normalize again.tcl]; package provide rel 1.0}
set ::again 0
package require rel
puts [package files rel]
info script override.tcl
package ifneeded ov 1.0 {package provide ov 1.0}
package require ov
puts [package files ov]
