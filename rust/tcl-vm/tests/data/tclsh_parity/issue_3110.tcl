# #3110: A rename that fails inside catch retires the name in the LSP: false W123 and lost navigation (#3056)
proc a {} {return 1}
catch {rename a a}
puts [a]
