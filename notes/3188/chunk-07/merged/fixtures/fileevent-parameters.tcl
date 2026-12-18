proc ::value {k} { return $k }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -parameters {param}
fileevent stdin readable {namespace ensemble configure ::dict -parameters {}}
puts [dict alpha x]
