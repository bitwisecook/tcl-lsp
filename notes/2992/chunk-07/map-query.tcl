proc ::value {tag key} { return [list $tag $key] }
set saved [namespace ensemble configure ::dict -map]
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::dict repla $saved alpha {::value A} beta {::value B}]
namespace ensemble configure ::dict -map
if {0} {namespace ensemble configure ::dict -map $saved}
puts [list [dict alpha sample] [dict beta sample]]
namespace ensemble configure ::dict -map $saved
puts [list [catch {dict alpha sample}] [catch {dict beta sample}]]
