proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
switch x {x {Make} default {}}
puts $absent
