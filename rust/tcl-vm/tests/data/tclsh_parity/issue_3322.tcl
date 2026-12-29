# #3322: Standalone runtime: `catch {tailcall …}` does not replace the procedure
proc p {} {puts [catch {tailcall set y 3} e]; return end}
puts <[p]>
