proc ::value {k} { return $k }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -subcommands {size}
time {namespace ensemble configure ::dict -subcommands {}} 0
puts [dict alpha x]
