# #3002: package version order, presence and usage messages.
package ifneeded foo 1.5 a
package ifneeded foo 1.2 b
package ifneeded foo 1.10 c
puts [package versions foo]
package ifneeded foo 1.2 bb
puts [package versions foo]
package forget foo
package ifneeded foo 2.0 a
package ifneeded foo 1.0 a
puts [package versions foo]
package provide bar 3.0
puts [list [package versions bar]]
puts [catch {package names x} r]:$r
puts [catch {package present nosuch} r]:$r
puts [catch {package present nosuch 1.2} r]:$r
puts [catch {package present -exact nosuch 1.2} r]:$r
puts [catch {package present} r]:$r
puts [catch {package require} r]:$r
puts [catch {package vsatisfies 1} r]:$r
puts [catch {package vcompare 1} r]:$r
puts [catch {package ifneeded baz 1.2a1 {}} r]:$r
puts [catch {package provide} r]:$r
puts [catch {package present bar 4} r]:$r
puts [catch {package present -exact bar 3.1} r]:$r
