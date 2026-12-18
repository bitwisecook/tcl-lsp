proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
rename Make {}
catch {Make}
puts $absent
