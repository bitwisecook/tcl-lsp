# #3040: TclVM cannot configure the built-in dict ensemble
namespace eval ::probe {
    proc value {key} { return [list supplied $key] }
    namespace ensemble create -command ::probe::table -map {read ::probe::value}
}
namespace ensemble configure ::probe::table -map {renamed ::probe::value}
puts [list user [::probe::table renamed sample]]

puts [list builtin [namespace ensemble exists ::dict]]
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved audit_value ::probe::value]
puts [list added [dict audit_value sample] size [dict size {a 1}]]
namespace ensemble configure ::dict -map $saved
puts [list restored [catch {dict audit_value sample}]]
