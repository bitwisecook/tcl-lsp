package unknown {}
package ifneeded auditForget 1.0 {package provide auditForget 1.0}
package ifneeded auditForget 2.0 {package provide auditForget 2.0}
package ifneeded auditKeep 1.0 {package provide auditKeep 1.0}
package ifneeded auditForgetSibling 1.0 {package provide auditForgetSibling 1.0}
package provide auditForget 1.0
package provide auditProvidedOnly 3.0
package ifneeded auditLoaderOnly 1.0 {package provide auditLoaderOnly 1.0}
puts [list noop [catch {package forget} r] $r [package provide auditForget]]
puts [list forget [catch {package forget auditForget auditProvidedOnly none auditLoaderOnly auditForget} r] $r]
puts [list remaining [package provide auditForget] [package versions auditForget] [package ifneeded auditForget 1.0] [package provide auditProvidedOnly] [package versions auditLoaderOnly] [lsort [lsearch -all -inline -glob [package names] audit*]]]
puts [list require [catch {package require auditForget} r] $r [package require auditKeep] [package require auditForgetSibling]]
package ifneeded auditForget 3.0 {package provide auditForget 3.0}
puts [list reregister [package require auditForget]]
puts [list short [catch {package f auditForget} r] $r [package provide auditForget]]
puts [list unique [catch {package fo auditForget} r] $r [package provide auditForget]]
