# #2269: tclvm: `interp alias` with a qualified alias name does not create the namespace, and the two-argument describe form is missing
   interp alias {} ::vendor::unpack {} lindex
   puts [namespace exists ::vendor]
   puts [::vendor::unpack {a b c} 1]
   
