package unknown {}
set marker no
set errorCode NONE
package ifneeded witness 3.0 {set ::marker yes; package provide witness 3.0}
set rc [catch {package require -exact witness 3.0} result]
puts [list $rc $result [package provide witness] $marker $errorCode]
