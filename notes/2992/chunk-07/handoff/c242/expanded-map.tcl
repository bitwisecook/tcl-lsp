proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
dict alpha sample
namespace ensemble configure ::dict -map $saved {*}{}
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]
dict alpha sample
set options [list -map $saved]
namespace ensemble configure ::dict {*}$options
catch {dict alpha sample}
