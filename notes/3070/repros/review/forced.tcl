namespace eval lib {proc format args {return lib}; namespace export format}
namespace eval n {namespace import ::lib::format}
namespace eval other {interp alias {} ::other::format {} ::format; namespace export format}
namespace eval lib {namespace import -force ::other::format}
puts [info commands ::n::format]
puts [namespace eval n {format %d 5}]
puts [namespace origin ::n::format]
