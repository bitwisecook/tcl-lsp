proc show args {puts $args}
proc p x {string length $x}
trace add execution p {enterstep leavestep} show
p abc
