proc discover {name args} {
    package ifneeded $name 3.0 {set ::marker yes; package provide witness 2.0}
}
package unknown discover
set marker no
set errorCode NONE
set rc [catch {package require witness} result]
puts [list $rc $result [package provide witness] $marker $errorCode]
