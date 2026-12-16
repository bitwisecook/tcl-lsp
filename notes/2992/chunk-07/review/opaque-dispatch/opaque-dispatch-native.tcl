proc ::replacement {args} { return {size ::tcl::dict::size} }
proc ::dict_unknown {args} { return {::replacement} }
proc ::value {key} { return $key }
set redirects {replace ::replacement}
namespace ensemble configure ::dict -map $redirects
namespace ensemble configure ::dict -map [dict replace {} alpha ::value]
puts [catch {dict alpha sample}]
namespace ensemble configure ::dict -map [::tcl::dict::replace $redirects beta ::value]
puts [dict beta sample]
namespace ensemble configure ::dict -map [dict replace {} gamma ::value]
puts [catch {dict gamma sample}]
namespace ensemble configure ::dict -map {size ::tcl::dict::size} -unknown ::dict_unknown
namespace ensemble configure ::dict -map [dict replace {} delta ::value]
namespace ensemble configure ::dict -unknown {}
puts [catch {dict delta sample}]
