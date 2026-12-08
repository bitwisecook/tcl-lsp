package ifneeded theme 2.1 {package provide theme 2.1; foreach x 1 {error "ifneeded test" EI}}
puts [list [catch {package require theme 2.1} msg] $msg $::errorInfo]
package ifneeded plain 1 {error ordinary}
puts [list [catch {package require plain 1} msg] $msg $::errorInfo]
package ifneeded abrupt 1 {break}
puts [list [catch {package require abrupt 1} msg] $msg $::errorInfo]
package ifneeded noProvide 1 {}
puts [list [catch {package require noProvide 1} msg] $msg $::errorInfo]
proc failDiscovery args {error unavailable U}
package unknown failDiscovery
puts [list [catch {package require notHere 1.2} msg] $msg $::errorInfo]
