lappend auto_path [file join $::env(TCLLIB_2_0_DIR) modules]
package require clay
package require tool

proc timing {definer class} {
    set local 1
    unset -nocomplain ::timing_current_frame ::timing_method_ran
    $definer $class {
        set ::timing_current_frame [info exists local]
    }
    set reached 0
    set errorCode [catch {
        $definer $class {error stop}
        set reached 1
    } message]
    $definer $class method later {} {
        set ::timing_method_ran 1
        return later
    }
    set stored [expr {![info exists ::timing_method_ran]}]
    set receiver [$class new]
    set result [$receiver later]
    set freshReached 0
    set freshError [catch {
        $definer ${class}Fresh {error fresh-stop}
        set freshReached 1
    } freshMessage]
    puts [list $definer $::timing_current_frame $errorCode $message $reached $stored $result \
          $freshError $freshMessage $freshReached]
}
timing ::clay::define ::ClayTiming
timing ::tool::define ::ToolTiming
