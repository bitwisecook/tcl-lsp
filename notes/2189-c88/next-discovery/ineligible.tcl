proc discovery {name args} {
  package provide $name 1.0
  package ifneeded $name 2.0 {set ::loaded yes}
}
package unknown discovery
set loaded no
set rc [catch {package require ineligible 3.0} result]
puts [list $rc $result [package provide ineligible] $loaded $::errorCode]
