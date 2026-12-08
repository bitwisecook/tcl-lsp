#[test]
fn explore_keeps_script_dispatch_facts_separate_from_a_proc_named_top() {
    for name in ["top", "top2"] {
        let source = format!(
            "proc helper {{x}} {{return $x}}\n\
             proc other {{x}} {{return $x}}\n\
             proc {name} {{}} {{set cmd other; $cmd B}}\n\
             set cmd helper\n\
             puts [$cmd A]\n\
             puts [{name}]\n"
        );
        let output = run_tcl(&["explore", "--source", &source, "--json", "--dialect", "tcl8.6"]);
        let report: serde_json::Value = serde_json::from_str(&output).expect("explore JSON");
        let callees = report["unitScope"]["callees"].as_array().expect("unit scope callees");
        for (callee, argument) in [("::helper", "A"), ("::other", "B")] {
            let row = callees.iter().find(|row| row["name"] == callee);
            assert_eq!(
                row.map(|row| &row["positions"][0]),
                Some(&serde_json::json!({
                    "index": "0",
                    "verdict": format!("uniform literal {argument:?}"),
                })),
                "{name}: {callees:?}"
            );
        }
    }
}
