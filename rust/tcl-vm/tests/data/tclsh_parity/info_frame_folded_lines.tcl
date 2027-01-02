# `info frame` counts the lines that a backslash-newline folds (#3659).
if {[catch {info frame}]} {
    puts "no info frame"
    exit
}
proc at {frame} {
    array set of $frame
    puts "$of(type) $of(line) [info exists of(file)] [lrange $of(cmd) 0 1]"
}

proc body {} {
    set x \
        [info frame 0]
    at $x
    list a \
        b [at [info frame 0]] \
          \
        c [at [info  frame 0]]
    if {1} {
        set y \
            1
        at [info frame 0]
        foreach z {
            1
        } {
            list \
                [at [info frame 0]]
        }
    }
    at [info frame 0]
}
body

foreach one \
    1 {
    set y \
        2
    at [info frame 0]
    eval {
        set y \
            3
        at [info frame 0]
    }
}

# A literal keeps its lines in a variable.
set script {
    set y \
        1
    at [info frame 0]
    list [at [info frame 0]] \
        [at [info  frame 0]]
}
eval $script
if 1 $script
time $script
namespace eval space $script
namespace inscope space $script
uplevel #0 $script
proc carried {script} {
    eval $script
    uplevel 1 $script
}
carried $script
carried {
    set y \
        1
    at [info frame 0]
}

proc held {} {
    set script {
        set y \
            1
        at [info frame 0]
    }
    eval $script
    time {
        set z \
            1
        at [info frame 0]
    }
    catch {
        list \
            [at [info frame 0]]
    }
}
held

proc arms {value} {
    switch -- $value {
        a {
            set y \
                1
            at [info frame 0]
        }
        b {
            list \
                [at [info frame 0]]
        }
    }
}
arms a
arms b

if {[info tclversion] >= 8.5} {
    dict for {k v} {
        a 1
    } {
        set y \
            1
        at [info frame 0]
    }
    apply {{} {
        set y \
            1
        at [info frame 0]
    }}
}
if {[info tclversion] >= 8.6} {
    oo::class create Folded {
        variable a \
            b
        method m {} {
            set y \
                1
            at [info frame 0]
        }
        at [info frame 0]
    }
    [Folded new] m
}

# An error's line leaves the folded lines out.
proc fails {} {
    set y \
        1
    if {1} {
        set y \
            2
        error here
    }
}
catch {fails}
puts $errorInfo

# A body keeps its folded lines through a list, one written in a substitution
# only where the script around it is evaluated directly.
set made [list proc made {} {
    set y \
        1
    puts [info frame 0]
}]
eval $made
made
set body {
    set y \
        1
    puts [info frame 0]
}
eval [list proc carried {} $body]
carried
