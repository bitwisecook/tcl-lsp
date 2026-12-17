namespace eval lib {proc format args {return U}}
namespace eval n {namespace path ::lib
puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
