proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -map {*}{ }
puts [dict alpha sample]
namespace ensemble configure ::dict -sub {size}
puts [catch {dict alpha sample}]
namespace ensemble conf ::dict -sub {}
puts [dict alpha sample]
namespace ensemble conf ::dict -ma $saved
puts [catch {dict alpha sample}]
