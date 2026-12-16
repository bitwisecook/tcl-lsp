proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
puts [dict alpha sample]
namespace ensemble configure ::dict -subcommands {size}
namespace ensemble configure ::dict -subcommands
puts [catch {dict alpha sample}]
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved beta ::value]
puts [catch {dict beta sample}]
namespace ensemble configure ::dict -subcommands {}
puts [dict beta sample]
namespace ensemble configure ::dict -map $saved
puts [catch {dict beta sample}]
