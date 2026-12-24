# #3002: what a failing `package unknown` or `package ifneeded` script leaves in errorInfo.
proc h args {error bad}
package unknown h
catch {package require nope}
puts $errorInfo
proc p {} {package require nope}
catch p
puts $errorInfo
package unknown {}
catch {package require nope}
puts $errorInfo
package ifneeded bad 1 {error worse}
catch {package require bad}
puts $errorInfo
package unknown h
package require nope
