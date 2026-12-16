proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -map {*}{ }
dict alpha sample
namespace ensemble configure ::dict -sub {size}
catch {dict alpha sample}
namespace ensemble conf ::dict -sub {}
dict alpha sample
namespace ensemble conf ::dict -ma $saved
catch {dict alpha sample}
