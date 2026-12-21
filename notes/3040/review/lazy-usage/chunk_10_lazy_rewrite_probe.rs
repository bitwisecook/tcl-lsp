use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

#[test]
fn successful_dispatch_preserves_cached_dictionary() {
    let mut observations = Vec::new();
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        for (route, command) in [
            ("dict", b"dict size $cached".as_slice()),
            ("forward", b"::replayForward size $cached".as_slice()),
        ] {
            let mut interp = Interp::new();
            interp.set_runtime_version(version);
            assert_eq!(
                interp.eval_str(
                    b"oo::object create ::replayForward; oo::objdefine ::replayForward forward size ::tcl::dict::size"
                ),
                Code::Ok
            );
            assert_eq!(
                interp.eval_str(b"set cached [dict create key value]"),
                Code::Ok
            );
            let dictionary = interp.get_obj_result();
            // The Tcl variable keeps this object live across the dispatch.
            let before = unsafe { (*dictionary).bytes.is_null() };
            assert!(before);
            assert_eq!(interp.eval_str(command), Code::Ok);
            assert_eq!(interp.result_bytes(), b"1");
            let after = unsafe { (*dictionary).bytes.is_null() };
            println!("{version:?} {route} before={before} after={after}");
            observations.push(after);
        }
    }
    assert_eq!(observations, vec![true; 6]);
}
