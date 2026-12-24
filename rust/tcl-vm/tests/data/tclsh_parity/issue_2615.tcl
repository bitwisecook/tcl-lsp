# #2615: Bytecode: foreach treats a computed varlist as a literal binding name
set vars {x y}
foreach $vars {1 2} {puts [list $x $y]}
