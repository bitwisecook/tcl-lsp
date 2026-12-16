proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
puts [dict alpha sample]
namespace ensemble configure ::dict -map $saved {*}{}
puts [catch {dict alpha sample}]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
puts [dict alpha sample]
set options [list -map $saved]
namespace ensemble configure ::dict {*}$options
puts [catch {dict alpha sample}]
