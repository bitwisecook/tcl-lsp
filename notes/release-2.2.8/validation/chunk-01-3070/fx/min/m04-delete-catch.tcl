namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {namespace import ::lib::format}
catch {namespace delete ::lib}
namespace eval n {puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
