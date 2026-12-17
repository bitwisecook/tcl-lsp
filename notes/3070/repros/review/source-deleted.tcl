namespace eval lib {proc format args {return imported}; namespace export format}
namespace eval n {namespace import ::lib::format}
rename ::lib::format {}
puts [info commands ::n::format]
puts [catch {namespace eval n {format %b 5}} r] 
puts $r
