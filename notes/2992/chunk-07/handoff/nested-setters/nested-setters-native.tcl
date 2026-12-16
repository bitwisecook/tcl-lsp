proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
set queried [namespace ensemble configure ::dict -map]
set skipped [expr {0 && [namespace ensemble configure ::dict -map $saved]}]
puts [dict alpha sample]
set ignored [namespace ensemble configure ::dict -map $saved]
puts [catch {dict alpha sample}]
set reinstalled [namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]]
set observed [dict alpha sample]
puts $observed
set final [namespace ensemble configure ::dict -map $saved]
puts [catch {dict alpha sample}]
