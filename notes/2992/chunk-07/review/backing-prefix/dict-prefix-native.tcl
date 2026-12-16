proc ::replacement {args} { return {size ::tcl::dict::size} }
proc ::dict_unknown {args} { return {::replacement} }
proc ::value {key} { return $key }
namespace ensemble configure ::dict -prefixes 0 -unknown ::dict_unknown
namespace ensemble configure ::dict -map [dict repla {} alpha ::value]
namespace ensemble configure ::dict -unknown {}
puts [catch {dict alpha sample}]
