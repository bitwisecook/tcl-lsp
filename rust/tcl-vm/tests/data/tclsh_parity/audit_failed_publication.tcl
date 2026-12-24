# #3005: a refused coroutine, rename or alias leaves no namespace.
puts [catch {coroutine ::nohold::c eval {puts body; yield 1}} r]:$r
puts [namespace exists ::nohold]
puts [catch {rename nosuch ::nh2::x} r]:$r
puts [namespace exists ::nh2]
namespace eval ::here {interp alias {} rel::a {} list}
puts [list [namespace exists ::rel] [namespace exists ::here::rel] [info commands ::rel::*] [info commands ::here::rel::*]]
