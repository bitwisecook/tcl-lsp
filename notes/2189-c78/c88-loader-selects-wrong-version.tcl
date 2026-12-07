package unknown {}
package ifneeded witness 3.0 {package provide witness 2.0}
puts [list [catch {package require witness} result] $result [package provide witness]]
