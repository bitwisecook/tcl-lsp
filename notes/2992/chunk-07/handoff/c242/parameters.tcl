proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -parameters {param}
catch {dict alpha sample}
namespace ensemble configure ::dict -parameters {}
dict alpha sample
namespace ensemble configure ::dict -map $saved
catch {dict alpha sample}
