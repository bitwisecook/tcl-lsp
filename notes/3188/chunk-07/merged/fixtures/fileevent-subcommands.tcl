proc ::value {k} { return $k }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -subcommands {size}
fileevent stdin readable {namespace ensemble configure ::dict -subcommands {}}
puts [dict alpha x]
