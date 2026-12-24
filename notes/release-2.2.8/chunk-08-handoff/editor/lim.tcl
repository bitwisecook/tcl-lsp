puts "tcl [info patchlevel]"
if {![catch {package require TclOO}] || [info commands oo::class] ne ""} {
  oo::class create C {method def {} {proc z {} {return [string length abc]}}; method shadow {} {proc string {args} {return local}}; method run {} {z}}
  C create a; C create b; a def; b def; b shadow; puts "nested proc: a=[a run] b=[b run]"
}
if {[info commands coroutine] ne ""} {
  proc g {} {yield; while 1 {yield fromcoro}}
  namespace eval q {coroutine string ::g; puts "coroutine shadow: [string length abc]"}
}
namespace eval r {interp create string; puts "interp shadow: [catch {string length abc} m] $m"}
