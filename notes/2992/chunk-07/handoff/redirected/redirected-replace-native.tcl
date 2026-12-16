proc ::replacement {args} { return {size ::tcl::dict::size} }
proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map {replace ::replacement}
namespace ensemble configure ::dict -map [dict replace {} alpha ::value]
puts [catch {dict alpha sample}]
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]
puts [dict alpha sample]
namespace ensemble configure ::dict -map $saved
puts [catch {dict alpha sample}]
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved replace ::replacement]
namespace ensemble configure ::dict -map [dict repla {} beta ::value]
puts [catch {dict beta sample}]
namespace ensemble configure ::dict -map {replace ::replacement}
namespace ensemble configure ::dict -map {} -map [dict replace {} gamma ::value]
puts [catch {dict gamma sample}]
