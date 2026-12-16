proc ::replacement {args} { return {size ::tcl::dict::size} }
proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map {replace ::replacement}
namespace ensemble configure ::dict -map [dict replace {} alpha ::value]
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]
dict alpha sample
namespace ensemble configure ::dict -map $saved
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved replace ::replacement]
namespace ensemble configure ::dict -map [dict repla {} beta ::value]
catch {dict beta sample}
namespace ensemble configure ::dict -map {replace ::replacement}
namespace ensemble configure ::dict -map {} -map [dict replace {} gamma ::value]
catch {dict gamma sample}
