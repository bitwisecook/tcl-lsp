namespace eval lib {proc format args {return lib}; namespace export format}
namespace eval n {namespace import ::lib::format}
namespace eval other {proc format args {return other}; namespace export format}
namespace eval lib {namespace import -force ::other::format}
puts [namespace eval n {format x}]
rename ::other::format {}
puts [list [info commands ::lib::format] [info commands ::n::format]]
namespace eval n {puts [catch {format %b 5}]}
