proc ::value {k} { return $k }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -parameters {param}
time {namespace ensemble configure ::dict -parameters {}} 0
puts [dict alpha x]
