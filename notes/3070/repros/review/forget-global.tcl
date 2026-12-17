namespace eval lib {proc format args {return lib}; namespace export format}
namespace import -force ::lib::format
namespace forget ::lib::format
puts [list [info commands ::format]]
puts [catch {format %b 5}]
