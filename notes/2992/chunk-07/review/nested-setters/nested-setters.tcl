proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
set queried [namespace ensemble configure ::dict -map]
set skipped [expr {0 && [namespace ensemble configure ::dict -map $saved]}]
dict alpha sample
set ignored [namespace ensemble configure ::dict -map $saved]
catch {dict alpha sample}
set reinstalled [namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]]
set observed [dict alpha sample]
set final [namespace ensemble configure ::dict -map $saved]
catch {dict alpha sample}
