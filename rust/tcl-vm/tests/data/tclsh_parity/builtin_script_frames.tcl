# A script or command a builtin evaluates logs its own frame below the builtin's.
proc say body {proc p {} $body; catch p; puts $::errorInfo; puts ---}
say {time {error x}}
say {time {if 1 {error x}}}
say {set e {[error in] + 1}; expr $e}
say {expr {[error x]+1}}
say {set e {1+a}; expr $e}
say {interp eval {} {error x}}
say {interp create k; interp eval k {error x}}
say {k eval {error x}}
say {lsort -command {string length} {1 2}}
say {lsort -command {list} {1 2}}
if {[info commands apply] ne ""} {
    say {set t 1; trace add variable t write {error x}; set t 2}
    say {lsort -command {apply {{a b} {error x}}} {1 2}}
}
if {[package vcompare [info tclversion] 9.0] >= 0} {
    say {regsub -command a aa {error}}
    say {regsub -all -command a aa {apply {x {error x}}}}
}
