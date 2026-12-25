# #2269: tclvm: `interp alias` with a qualified alias name does not create the namespace, and the two-argument describe form is missing
   interp alias {} ::vendor::unpack {} lindex
   puts [interp alias {} ::vendor::unpack]     ;# lindex
   
