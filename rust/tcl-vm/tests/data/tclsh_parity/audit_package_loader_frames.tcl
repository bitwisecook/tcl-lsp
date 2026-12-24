# #3002: the frames a failing package script adds.
package ifneeded er 1.0 {error boom}
catch {package require er} r; puts $r; puts $::errorInfo
package ifneeded br 1.0 {break}
puts [catch {package require br} r]:$r; puts $::errorInfo
package ifneeded up 1.0 {}
puts [catch {package require up} r]:$r; puts $::errorInfo
