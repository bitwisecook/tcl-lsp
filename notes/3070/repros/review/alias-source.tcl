namespace eval lib {proc format args {return imported}; namespace export format}
namespace eval n {namespace import ::lib::format}
interp alias {} ::lib::format {} ::format
puts [info commands ::n::format]
puts [catch {namespace origin ::n::format} o]$o
puts [catch {namespace eval n {format %b 5}} r]$r
