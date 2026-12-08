package unknown {}
set marker no
set errorCode NONE
package ifneeded witness 3.0 {set ::marker yes}
set rc [catch {package require witness} result]
puts [list $rc $result [package provide witness] $marker $errorCode]
