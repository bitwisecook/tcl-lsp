proc plain {} {return A}
proc quotedPlain {} {return "A[B"}
proc escapedBraces {} {return \{\}}
proc escapedDelimiters {} {return "\$x\[error\]"}
proc continuation {} {return "a\
  b"}
proc bracedContinuation {} {return {a\
  b}}
proc nested {} {if 1 {return \101}; return fallback}
proc dynamicDollar {} {set x C; return "\101$x"}
proc caught {} {catch {return "\101"} r; return $r}
proc generic {} {return -code ok "\101"}
puts [list [plain] [escapedBraces] [escapedDelimiters] [continuation] [bracedContinuation] [nested] [dynamicDollar] [caught] [generic]]
