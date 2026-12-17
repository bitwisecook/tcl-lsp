namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {namespace import ::lib::format; namespace export format}
namespace eval m {namespace import ::n::format
puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
