proc marker {} {return \$\{missing\}}
proc inactive {} {return "\133error boom\135"}
proc control {} {return "\\\x41"}
proc odd {} {return \-foo}
proc spaced {} {return red\ blue}
proc raw {} {return {red\
 blue}}
proc nonbmp {} {return "\U0001F600"}
proc swallow {} {return "\x4445"}
puts [list [marker] [inactive] [control] [odd] [spaced] [raw] [string length [nonbmp]] [swallow]]
