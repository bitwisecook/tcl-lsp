set ::innerResult [package require innerPkg]
source [file join $::base again.tcl]
package provide outerPkg 1.0
