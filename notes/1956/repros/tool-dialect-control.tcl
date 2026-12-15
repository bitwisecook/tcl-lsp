lappend auto_path [file join $env(TCLLIB_2_0_DIR) modules]
package require tool
namespace eval ::ToolProbe {
    ::tool::define ::ToolProbe::Original {
        method read {} {return sample}
        method dispatch {} {return [my read]}
    }
    set object [::ToolProbe::Original new]
    puts [list [info object isa class ::ToolProbe::Original] [$object dispatch]]
}
