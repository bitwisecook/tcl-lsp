package unknown {}
set marker no
package ifneeded witness 3.0 {set ::marker yes; package provide witness 2.0}
set rc [catch {package require witness} result]
puts [list ordinary $rc $result [package provide witness] $marker]
package forget witness
set marker no
package ifneeded witness 2.1 {set ::marker yes; package provide witness 2.0}
set rc [catch {package require witness 2.0} result]
puts [list compatible $rc $result [package provide witness] $marker]
package forget witness
set marker no
package ifneeded witness 3.1 {set ::marker yes; package provide witness 2.0}
set rc [catch {package require witness 3.0} result]
puts [list incompatible $rc $result [package provide witness] $marker]
package forget witness
set marker no
package ifneeded witness 3.0 {set ::marker yes; package provide witness 2.0}
set rc [catch {package require -exact witness 3.0} result]
puts [list selected_exact $rc $result [package provide witness] $marker]
package forget witness
set marker no
package ifneeded witness 3.0 {set ::marker yes; package provide witness 3.0}
set rc [catch {package require -exact witness 2.0} result]
puts [list unselected_exact $rc $result [package provide witness] $marker]
package forget witness
proc discover {name args} {package provide $name 2.0; package ifneeded $name 3.0 {set ::marker yes}}
package unknown discover
set marker no
set rc [catch {package require witness} result]
puts [list callback_loader $rc $result [package provide witness] $marker]
