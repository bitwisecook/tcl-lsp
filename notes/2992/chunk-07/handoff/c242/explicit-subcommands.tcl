proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
dict alpha sample
namespace ensemble configure ::dict -subcommands {size}
namespace ensemble configure ::dict -subcommands
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved beta ::value]
catch {dict beta sample}
namespace ensemble configure ::dict -subcommands {}
dict beta sample
namespace ensemble configure ::dict -map $saved
catch {dict beta sample}
