namespace eval lib {proc format args {return imported}; namespace export format}
namespace eval keep {}
namespace eval n {namespace import ::lib::format}
rename ::n::format ::keep::format
puts [namespace origin ::keep::format]
rename ::lib::format {}
puts [info commands ::keep::format]
puts [catch {namespace eval keep {format %b 5}} r]$r
