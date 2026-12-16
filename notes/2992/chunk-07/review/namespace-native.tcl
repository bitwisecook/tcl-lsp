proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace eval ::probe { namespace ensemble configure dict -map [dict replace $::saved alpha ::value] }
puts [dict alpha sample]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace eval ::probe { namespace ensemble configure dict -map $::saved }
puts [catch {dict alpha sample}]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
if {1} {namespace ensemble configure ::dict -map $saved}
puts [catch {dict alpha sample}]
