proc discover {name args} {
  package provide $name 1.0
  package ifneeded $name 2.0 {set ::loaded yes}
}
package unknown discover
set loaded no
set rc [catch {package require conflict_loader 2.0} result]
puts [list $rc $result [package provide conflict_loader] $loaded]
