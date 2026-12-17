namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {if {1} {namespace import ::lib::format}
puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
