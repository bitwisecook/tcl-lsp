proc ::value {key} { return $key }
rename ::tcl::dict::replace ::original
proc ::tcl::dict::replace {args} { return {size ::tcl::dict::size} }
namespace ensemble configure ::dict -map [dict replace {} alpha ::value]
puts [catch {dict alpha sample}]
