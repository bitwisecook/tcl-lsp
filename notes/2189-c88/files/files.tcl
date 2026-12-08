package unknown {}
package ifneeded auditFile 1.0 {source file-provider.tcl}
puts [list loaded [package require auditFile]]
set status [catch {package files auditFile} result]
if {$status == 0} {
    set result [lmap item $result {file tail $item}]
}
puts [list files $status $result]
puts [list forget [catch {package forget auditFile} result] $result]
puts [list forgotten [catch {package files auditFile} result] $result]
